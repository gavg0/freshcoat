//! The shapes and effects from files that the pictures in a bundle are drawn with. They come as text and nothing more: what
//! isn't in the library yet waits until somebody says yes. Until then its pictures look as they did where they come from, which
//! the bundle has as photos.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Bundle, BundleError, Imported, parts::Part, parts::Staged, tidy::tidy};
use crate::{
    Own, OwnFile, PictureID, ShapeKind, WaitingShape, WallpaperFolder,
    folder::{copied, write_atomic},
    own::{came_in, last_name},
    picture::Picture,
};

/// The Shapes folder isn't read any further either.
const MOST: usize = 200;
/// So many different pictures look like one still. Every one of them gets a copy of it.
const ALIKE: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct ShapeEntry {
    pub id: String,
    pub text: String,
}

fn needs(picture: &Picture, folder: &WallpaperFolder) -> bool {
    picture.recipe.own().any(|own| !folder.shape_file(own.id()).is_file())
}

impl Bundle {
    pub(super) fn gather_shapes(&mut self, folder: &WallpaperFolder) {
        let own: BTreeSet<Own> = self.pictures.iter().flat_map(|picture| picture.recipe.every_own()).collect();
        let entry = |own: Own| Some(ShapeEntry { id: own.id().to_owned(), text: folder.shape_to_go(own.id())? });
        self.shapes = own.into_iter().filter_map(entry).collect();
        for picture in self.pictures.iter().filter(|picture| picture.recipe.own().next().is_some()) {
            let Some(still) = Part::still(&folder.last_drawn(&last_name(&picture.recipe))) else { continue };
            self.last.insert(picture.id.clone(), still.photo.clone());
            if !self.photos.iter().chain(&self.stills).any(|part| part.photo == still.photo) {
                self.stills.push(still);
            }
        }
    }

    /// Takes over what its pictures use, and drops the rest. Its photos are all of the file's still.
    pub(super) fn read_shapes(&mut self, shapes: Vec<Value>, last: BTreeMap<PictureID, String>) {
        let mut used: BTreeSet<Own> = self.pictures.iter().flat_map(|picture| picture.recipe.every_own()).collect();
        // Files that differ only in that are one file on most Macs.
        let mut names = BTreeSet::new();
        for entry in shapes.into_iter().take(MOST).filter_map(|entry| ShapeEntry::deserialize(entry).ok()) {
            let is_used = Own::checked(&entry.id).is_some_and(|own| used.remove(&own));
            if is_used && entry.text.len() <= OwnFile::MOST_BYTES && names.insert(entry.id.to_lowercase()) {
                self.shapes.push(entry);
            }
        }
        let has_shape = |id: &PictureID| self.pictures.iter().any(|picture| picture.id == *id && picture.recipe.own().next().is_some());
        self.last = last;
        self.last.retain(|id, _| has_shape(id));
        let names: BTreeSet<&String> = self.last.values().collect();
        self.stills = self.photos.iter().filter(|photo| names.contains(&photo.photo) && photo.can_be_still()).cloned().collect();
        let mut alike: BTreeMap<&str, BTreeSet<String>> = self.stills.iter().map(|still| (still.photo.as_str(), BTreeSet::new())).collect();
        for picture in &self.pictures {
            let Some(name) = self.last.get(&picture.id) else { continue };
            let is_one = alike.get_mut(name.as_str()).is_some_and(|alike| {
                let looks = last_name(&picture.recipe);
                alike.contains(&looks) || alike.len() < ALIKE && alike.insert(looks)
            });
            if !is_one {
                self.last.remove(&picture.id);
            }
        }
    }

    /// Gives every shape in it the name it has here, or gets here. The same text is the same shape, also when it is an included
    /// one by now. Another one under a name that is taken gets a new name.
    pub fn settle(&mut self, folder: &WallpaperFolder) {
        if self.shapes.is_empty() {
            return;
        }
        // By text and id: those here first, then those that wait.
        let mut known: Vec<(String, String)> = Vec::new();
        for file in folder.shape_files() {
            let kept = folder.kept_shape(&file.id).map(|kept| kept.text);
            known.extend(file.text.ok().into_iter().chain(kept).map(|text| (text, file.id.clone())));
        }
        let waiting = folder.all_waiting_shapes().into_iter().filter(|(id, _)| !folder.shape_file(id).is_file());
        known.extend(waiting.map(|(id, shape)| (shape.text, id)));
        let was_here = |entry: &ShapeEntry| {
            folder.kept_shape(&entry.id).is_some_and(|kept| kept.text == entry.text) && folder.waiting_shape(&entry.id).is_none()
        };
        let mut taken: BTreeSet<String> = self.shapes.iter().map(|entry| entry.id.to_lowercase()).collect();
        let is_known = |entry: &ShapeEntry| was_here(entry) || known.iter().any(|(text, _)| *text == entry.text);
        self.shapes.retain(|entry| {
            let Some((included, own)) = came_in(&entry.text).zip(Own::checked(&entry.id)).filter(|_| !is_known(entry)) else { return true };
            for picture in &mut self.pictures {
                if picture.recipe.shape() == Some(ShapeKind::Own(own)) {
                    picture.recipe.take_included(own, included);
                    *picture = tidy(picture);
                    self.last.remove(&picture.id);
                }
            }
            false
        });
        let mut names: BTreeMap<Own, Own> = BTreeMap::new();
        for entry in &mut self.shapes {
            let same = || known.iter().filter(|(text, _)| *text == entry.text).map(|(_, id)| id);
            let id = match same().find(|id| **id == entry.id).or_else(|| same().next()) {
                Some(id) => id.clone(),
                None if folder.is_free_shape_id(&entry.id) || was_here(entry) => entry.id.clone(),
                None => folder.free_shape_id_but(&entry.id, |id| taken.contains(id)),
            };
            taken.insert(id.to_lowercase());
            let (Some(old), Some(own)) = (Own::checked(&entry.id), Own::checked(&id)) else { continue };
            match OwnFile::read(&id, &entry.text) {
                Ok(file) if !own.is_here() => own.is_called(file.title),
                _ => own.remember_title(old.title()),
            }
            names.insert(old, own);
            entry.id = id;
        }
        self.pictures.iter_mut().for_each(|picture| picture.recipe.rename_own(|own| names.get(&own).copied().unwrap_or(own)));
        let mut seen = BTreeSet::new();
        self.shapes.retain(|entry| seen.insert(entry.id.clone()));
    }

    /// The ones that this library doesn't have, not even among those that wait. Once it is settled.
    pub fn new_shapes(&self, folder: &WallpaperFolder) -> usize {
        let is_known = |entry: &ShapeEntry| {
            let waits = || folder.waiting_shape(&entry.id).is_some_and(|waiting| waiting.text == entry.text);
            folder.shape_file(&entry.id).is_file() || waits()
        };
        self.shapes.iter().filter(|entry| !is_known(entry)).count()
    }

    /// The ones that wait for a yes once its pictures are here. Once it is settled.
    pub fn asks_for(&self, folder: &WallpaperFolder) -> Vec<Own> {
        self.shapes.iter().filter(|entry| !folder.shape_file(&entry.id).is_file()).filter_map(|entry| Own::checked(&entry.id)).collect()
    }

    /// What isn't here waits, and how its pictures looked is kept. Once it is settled.
    pub(super) fn add_shapes(&self, staged: &Staged, folder: &WallpaperFolder, done: &mut Imported) -> Result<(), BundleError> {
        for entry in self.shapes.iter().filter(|entry| !folder.shape_file(&entry.id).is_file()) {
            let waiting = WaitingShape { text: entry.text.clone(), came_with: self.from.clone() };
            match folder.waiting_shape(&entry.id) {
                Some(before) if before.text == waiting.text => {}
                // It would take the place of another one, by a name that only looks different.
                Some(_) => return Err(BundleError::Damaged),
                None => folder.let_shape_wait(&entry.id, &waiting)?,
            }
        }
        done.shapes = self.asks_for(folder);
        for picture in self.pictures.iter().filter(|picture| needs(picture, folder)) {
            let place = folder.last_drawn(&last_name(&picture.recipe));
            if let Some(still) = self.last.get(&picture.id).and_then(|name| staged.still(name)).filter(|_| !place.exists()) {
                copied(still, &place)?;
            }
        }
        Ok(())
    }

    /// The stills of some of its pictures, to show them before anybody has said yes.
    pub(super) fn lay_stills(&self, of: &[&Picture], folder: &WallpaperFolder) -> Result<(), BundleError> {
        for picture in of {
            let name = self.last.get(&picture.id);
            let Some(still) = self.stills.iter().find(|still| Some(&still.photo) == name) else { continue };
            let mut bytes = Vec::new();
            still.copy(&mut bytes)?;
            write_atomic(&folder.last_drawn(&last_name(&picture.recipe)), &bytes)?;
        }
        Ok(())
    }
}

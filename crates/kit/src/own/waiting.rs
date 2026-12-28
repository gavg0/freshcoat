//! Shapes that came with somebody's pictures and that nobody has said yes to yet. They lie in `Shapes/.waiting`, where nothing
//! draws with them.

use std::{
    collections::{BTreeMap, HashSet},
    fs, io,
    path::PathBuf,
    time::SystemTime,
};

use serde::{Deserialize, Serialize};

use super::{Own, OwnFile, shelf::checked};
use crate::{WallpaperFolder, folder::documents};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaitingShape {
    pub text: String,
    /// The name of the file it was in.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub came_with: String,
}

impl WaitingShape {
    /// What it says about itself. None when this version can't read it.
    pub fn about(&self, id: &str) -> Option<OwnFile> {
        OwnFile::read(id, &self.text).ok()
    }
}

impl WallpaperFolder {
    pub(super) fn waiting_shape_file(&self, id: &str) -> PathBuf {
        self.waiting_shapes().join(format!("{id}.json"))
    }

    pub fn waiting_shape(&self, id: &str) -> Option<WaitingShape> {
        let is_small = |file: &PathBuf| file.metadata().is_ok_and(|about| about.len() <= 8 * OwnFile::MOST_BYTES as u64);
        let file = Some(self.waiting_shape_file(checked(id).ok()?)).filter(is_small)?;
        self.read(&file).filter(|shape: &WaitingShape| shape.text.len() <= OwnFile::MOST_BYTES)
    }

    /// All of them by their ids.
    pub fn all_waiting_shapes(&self) -> BTreeMap<String, WaitingShape> {
        let files = documents(&self.waiting_shapes());
        let ids = files.iter().filter_map(|file| file.file_stem()?.to_str());
        ids.filter_map(|id| Some((id.to_owned(), self.waiting_shape(id)?))).collect()
    }

    pub fn let_shape_wait(&self, id: &str, shape: &WaitingShape) -> io::Result<()> {
        self.write(shape, &self.waiting_shape_file(checked(id)?))
    }

    /// Lets go of those no picture needs, and of those that are used by now, once they are older than `before`.
    pub fn sweep_waiting_shapes(&self, needed: &HashSet<Own>, before: SystemTime) {
        for file in documents(&self.waiting_shapes()) {
            let own = file.file_stem().and_then(|id| id.to_str()).and_then(Own::checked);
            let is_needed = own.is_some_and(|own| needed.contains(&own) && !self.shape_file(own.id()).is_file());
            let is_old = file.metadata().and_then(|about| about.modified()).is_ok_and(|changed| changed < before);
            if !is_needed && is_old {
                let _ = fs::remove_file(file);
            }
        }
    }
}

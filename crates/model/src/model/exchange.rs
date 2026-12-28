//! Pictures and collections as a file, out and in.

use std::{path::PathBuf, rc::Rc};

use freshcoat_desktop::{reveal, save_panel};
use freshcoat_kit::{
    Bundle, CollectionID, Imported, PhotoBaseSource, Picture, PictureID, Recipe, WallpaperCollection,
    bundle::{BundleError, EXTENSION},
};
use gpui::{Context, Task};

use super::{WallpaperModel, notices::Perform, photos::count};

/// Neither a folder nor a hidden file.
pub(super) fn file_name(name: &str) -> String {
    let name = name.replace(['/', ':'], "-");
    let name = name.trim_start_matches('.').trim();
    if name.is_empty() { "Freshcoat".to_owned() } else { name.to_owned() }
}

impl WallpaperModel {
    /// Asks where, and writes the pictures and the collections with everything they show into one file.
    pub fn export(&mut self, pictures: Vec<PictureID>, collections: Vec<CollectionID>, cx: &mut Context<Self>) {
        let name = self.export_name(&pictures, &collections);
        // A lab never opens a panel.
        let lab = freshcoat_ui::lab::is_driven().then(|| self.folder.root.join(format!("{name}.{EXTENSION}")));
        let asked = lab.is_none().then(|| save_panel(&name, &[EXTENSION], "Export"));
        cx.spawn(async move |this, cx| {
            let file = match asked {
                Some(asked) => asked.await,
                None => lab,
            };
            let Some(file) = file else { return };
            if let Ok(written) = this.update(cx, |model, cx| model.export_to(file, pictures, collections, cx)) {
                written.await;
            }
        })
        .detach();
    }

    /// The name the file gets: the one thing in it, or how many.
    pub fn export_name(&self, pictures: &[PictureID], collections: &[CollectionID]) -> String {
        let name = match (pictures, collections) {
            ([one], []) => self.picture(one).map(|picture| picture.name.clone()),
            ([], [one]) => self.collection(one).map(|collection| collection.name.clone()),
            (many, []) => Some(format!("{} pictures", many.len())),
            (_, many) => Some(format!("{} collections", many.len())),
        };
        file_name(&name.unwrap_or_default())
    }

    /// Whether it worked. A notice says so either way.
    pub fn export_to(
        &mut self,
        file: PathBuf,
        pictures: Vec<PictureID>,
        collections: Vec<CollectionID>,
        cx: &mut Context<Self>,
    ) -> Task<bool> {
        let (folder, to) = (self.folder.clone(), file.clone());
        // Whoever gets them sees them that way before they say yes to a shape.
        let drawn = self.draw_last(cx);
        let written = cx.background_executor().spawn(async move {
            drawn.await;
            let bundle = Bundle::gather(&folder, &pictures, &collections);
            if bundle.is_empty() {
                return Err("There is nothing to export any more.".to_owned());
            }
            bundle.write(&to).map_err(|error| format!("That couldn't be exported: {error}"))?;
            let recipes: Vec<Recipe> = bundle.pictures.iter().map(|picture| picture.recipe.clone()).collect();
            Ok((recipes, bundle.video_count(), to.metadata().map_or(0, |about| about.len())))
        });
        cx.spawn(async move |this, cx| {
            let written = written.await;
            let worked = written.is_ok();
            this.update(cx, |model, cx| match written {
                Ok((recipes, videos, bytes)) => {
                    let name = file.file_name().unwrap_or_default().to_string_lossy();
                    let mut text = format!("Exported {name}");
                    if videos > 0 {
                        text.push_str(&format!(", {} with {}", size(bytes), count(videos, "video")));
                    }
                    match model.waiting_videos(&recipes) {
                        0 => {}
                        1 => text.push_str(". 1 video isn't ready yet and went as a photo"),
                        many => text.push_str(&format!(". {many} videos aren't ready yet and went as photos")),
                    }
                    model.show_with(text, "Show in Finder", cx, move |_, _| reveal(std::slice::from_ref(&file)));
                }
                Err(problem) => model.show_problem(problem, cx),
            })
            .ok();
            worked
        })
    }

    /// Adds what is in a file to the library. Nothing here is changed, and the notice offers Undo. The answer names what came
    /// in, and is None when not all of it did.
    pub fn import(&mut self, file: PathBuf, cx: &mut Context<Self>) -> Task<Option<Imported>> {
        let done = self.import_it(file, cx);
        cx.background_executor().spawn(async move { done.await.ok() })
    }

    /// `import`, for a caller that has to know what came in before it failed.
    pub fn import_it(&mut self, file: PathBuf, cx: &mut Context<Self>) -> Task<Result<Imported, Imported>> {
        self.import_began();
        let folder = self.folder.clone();
        let read = cx.background_executor().spawn(async move {
            let mut came = Imported::default();
            let done = Bundle::read(&file).and_then(|bundle| bundle.import_into(&folder, &mut came));
            (done, came)
        });
        let (tell, answer) = async_channel::bounded(1);
        // On its own, so leaving the page doesn't lose half of it.
        cx.spawn(async move |this, cx| {
            let (done, came) = read.await;
            this.update(cx, |model, cx| {
                model.import_ended(cx);
                match done {
                    Ok(()) => model.imported(&came, cx),
                    Err(ref error) => model.imported_in_part(&came, error, cx),
                }
                tell.try_send(done.map(|()| came.clone()).map_err(|_| came)).ok();
            })
            .ok();
        })
        .detach();
        cx.background_executor().spawn(async move { answer.recv().await.unwrap_or(Err(Imported::default())) })
    }

    fn imported(&mut self, imported: &Imported, cx: &mut Context<Self>) {
        self.read_waiting_shapes();
        self.reload(cx);
        self.driver.changed();
        // Not by what was in memory: the folder is watched, so the new ones can be there already.
        let (new, shelves, videos) = (imported.new_pictures.clone(), imported.new_collections.clone(), imported.new_videos.clone());
        self.note_came(&new, &shelves, cx);
        if new.is_empty() && shelves.is_empty() && !videos.is_empty() {
            let one = if videos.len() == 1 { self.showing_photos(&videos).next().map(|picture| picture.name.clone()) } else { None };
            let text = one.map_or_else(|| format!("Added {}", count(videos.len(), "video")), |one| format!("{one} moves now"));
            let undo = Self::out_again(new, shelves, videos);
            return self.show_with(text, "Undo", cx, move |model, cx| undo(model, cx));
        }
        if let ([], [], [first, ..]) = (&new[..], &shelves[..], &imported.shapes[..]) {
            return self.show(format!("{} came along for a picture that is here already", first.title()), cx);
        }
        if new.is_empty() && shelves.is_empty() {
            let nothing = imported.pictures.is_empty() && imported.collections.is_empty();
            let text = match (nothing, imported.unreadable) {
                (true, 0) => "There is nothing in this file.",
                (true, _) => "Everything in this file is from a newer Freshcoat. Update this one first.",
                _ => "Everything in this file is here already.",
            };
            return if nothing { self.show_problem(text, cx) } else { self.show(text, cx) };
        }
        let mut text = format!("Added {}", self.what_came(&new, &shelves));
        if imported.without_photo > 0 {
            let missing = imported.without_photo;
            text.push_str(&format!(". {missing} {} photo isn't here", if missing == 1 { "picture's" } else { "pictures'" }));
        } else if imported.unreadable > 0 {
            text.push_str(&format!(". {} came from a newer Freshcoat and stayed out", imported.unreadable));
        }
        let undo = Self::out_again(new, shelves, videos);
        self.show_with(text, "Undo", cx, move |model, cx| undo(model, cx));
    }

    fn imported_in_part(&mut self, came: &Imported, error: &BundleError, cx: &mut Context<Self>) {
        self.read_waiting_shapes();
        self.reload(cx);
        let (new, shelves, videos) = (came.new_pictures.clone(), came.new_collections.clone(), came.new_videos.clone());
        self.note_came(&new, &shelves, cx);
        let what = match (new.is_empty() && shelves.is_empty(), videos.len()) {
            (true, 0) => return self.show_problem(format!("That couldn't be imported: {error}"), cx),
            (true, many) => count(many, "video"),
            _ => self.what_came(&new, &shelves),
        };
        self.driver.changed();
        let text = format!("Added {what}. The rest couldn't be imported: {error}");
        self.present(text.into(), true, [("Undo".into(), Self::out_again(new, shelves, videos))], 8, cx);
    }

    fn out_again(new: Vec<PictureID>, shelves: Vec<CollectionID>, videos: Vec<String>) -> Perform {
        Rc::new(move |model, cx| model.take_out_again(&new, &shelves, &videos, cx))
    }

    /// The pictures that show one of these photos as it is.
    fn showing_photos<'a>(&'a self, photos: &'a [String]) -> impl Iterator<Item = &'a Picture> {
        let is_one = |picture: &&Picture| match picture.recipe.photo().map(|photo| &photo.source) {
            Some(PhotoBaseSource::File(name)) => picture.recipe.is_plain_photo() && photos.contains(name),
            _ => false,
        };
        self.pictures.values().filter(is_one)
    }

    /// Undo for an import. A collection that couldn't be deleted keeps its pictures, and the notice says why it stays. `videos`
    /// are the photos whose video came with it: they stand still again.
    pub fn take_out_again(&mut self, pictures: &[PictureID], collections: &[CollectionID], videos: &[String], cx: &mut Context<Self>) {
        let shelves: Vec<WallpaperCollection> = collections.iter().filter_map(|id| self.collection(id)).cloned().collect();
        let mut gone = 0;
        for collection in &shelves {
            let deleted = WallpaperCollection { deleted_at: Some(collection.created_at), ..collection.clone() };
            gone += usize::from(self.save_collection(&deleted, cx));
        }
        if gone < shelves.len() {
            if gone > 0 {
                self.undone_in_part(cx);
            }
            return;
        }
        let pictures: Vec<_> = pictures.iter().filter_map(|id| self.picture(id)).cloned().collect();
        let worked = self.throw_away_last(&pictures, gone > 0, cx);
        if worked {
            self.forget_import(&pictures, videos, cx);
            self.show("Took it out again", cx);
        }
    }

    /// "Slow Halo", "Slow Halo with 6 pictures", "2 collections and 14 pictures"
    fn what_came(&self, pictures: &[PictureID], collections: &[CollectionID]) -> String {
        let shelf = match collections {
            [] => None,
            [one] => self.collection(one).map(|collection| collection.name.clone()),
            many => Some(format!("{} collections", many.len())),
        };
        let what = match pictures {
            [] => None,
            [one] => self.picture(one).map(|picture| picture.name.clone()).filter(|_| shelf.is_none()).or(Some("1 picture".to_owned())),
            many => Some(format!("{} pictures", many.len())),
        };
        match (shelf, what) {
            (Some(shelf), Some(what)) if collections.len() == 1 => format!("{shelf} with {what}"),
            (Some(shelf), Some(what)) => format!("{shelf} and {what}"),
            (Some(one), None) | (None, Some(one)) => one,
            (None, None) => "nothing".to_owned(),
        }
    }
}

/// "48 MB", as Finder counts.
fn size(bytes: u64) -> String {
    let megabytes = bytes as f64 / 1e6;
    match megabytes {
        ..1.0 => "less than 1 MB".to_owned(),
        ..1000.0 => format!("{megabytes:.0} MB"),
        _ => format!("{:.1} GB", megabytes / 1000.0),
    }
}

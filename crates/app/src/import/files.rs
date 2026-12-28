//! What is in files from outside, and how they come into the library.

use std::{collections::BTreeMap, fmt::Display, io::ErrorKind, path::PathBuf};

use freshcoat_kit::{
    Bundle, CollectionID, Date, Imported, Mode, Own, Picture, PictureID, PictureSlot, SunLight, WallpaperCollection, WallpaperFolder,
    bundle::BundleError,
};
use freshcoat_model::{Route, Section, WallpaperModel, every};
use gpui::{AsyncApp, Context, Entity};

/// One file and what came of reading it.
#[derive(Clone)]
pub struct Brought {
    pub file: PathBuf,
    pub name: String,
    pub inside: Result<Inside, String>,
}

/// A collection in a file, or the pictures in one that has none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thing {
    pub name: String,
    /// "4 pictures, with the sun"
    pub line: String,
    /// What it shows, the cover first. By the ids of the file.
    pub slots: Vec<PictureSlot>,
}

#[derive(Clone, Default)]
pub struct Inside {
    pub things: Vec<Thing>,
    pub pictures: usize,
    pub collections: Vec<String>,
    /// The first pictures' names, for a file without collections.
    pub names: Vec<String>,
    /// How many of the pictures move, because they came from a video.
    pub videos: usize,
    pub bytes: u64,
    pub unreadable: usize,
    /// What the shapes and effects are called that nobody here has said yes to.
    pub shapes: Vec<String>,
    /// All of it is in the library already, and there.
    pub known: Option<Route>,
}

impl Brought {
    /// What would come of adding it. Nothing when there is nothing new in it.
    pub fn news(&self) -> Option<&Inside> {
        self.inside.as_ref().ok().filter(|inside| inside.known.is_none() && inside.pictures + inside.collections.len() > 0)
    }
}

/// Reads all of them. Takes a moment, so not on the main thread.
pub fn look_into(files: Vec<PathBuf>, folder: &WallpaperFolder) -> Vec<Brought> {
    let here = Here::new(folder);
    let look = |file: PathBuf| {
        let name = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let settled = Bundle::read(&file).map(|mut bundle| {
            bundle.settle(folder);
            bundle
        });
        let inside = settled.map_err(|error| trouble(&error)).map(|bundle| Inside {
            pictures: bundle.pictures.len(),
            videos: bundle.video_count(),
            names: bundle.pictures.iter().take(3).map(|picture| picture.name.clone()).collect(),
            collections: bundle.collections.iter().map(|collection| collection.name.clone()).collect(),
            bytes: file.metadata().map_or(0, |about| about.len()),
            unreadable: bundle.unreadable,
            shapes: bundle.asks_for(folder).into_iter().map(|own| own.title().to_owned()).collect(),
            known: here.place(&bundle).filter(|_| !bundle.is_empty() && bundle.new_videos(folder) == 0 && bundle.new_shapes(folder) == 0),
            things: things(&bundle, &name),
        });
        Brought { file, name, inside }
    };
    files.into_iter().map(look).collect()
}

/// How many of its pictures a cover shows, the large one first.
pub const LOOKS: usize = 6;

/// The lights a cover shows, the most telling ones first.
const LIGHTS: [SunLight; LOOKS] = [SunLight::Golden, SunLight::Sunset, SunLight::Night, SunLight::Dawn, SunLight::Morning, SunLight::Noon];

fn things(bundle: &Bundle, file: &str) -> Vec<Thing> {
    if bundle.collections.is_empty() {
        let name = if let [one] = &bundle.pictures[..] { one.name.clone() } else { file.to_owned() };
        let slots = bundle.pictures.iter().take(LOOKS).map(|picture| PictureSlot::new(picture.id.clone())).collect();
        let line = Inside { pictures: bundle.pictures.len(), videos: bundle.video_count(), ..Inside::default() }.count();
        return if bundle.pictures.is_empty() { Vec::new() } else { vec![Thing { name, line, slots }] };
    }
    let thing = |own: &WallpaperCollection| {
        let pictures = || own.pictures.iter().take(LOOKS).map(|id| PictureSlot::new(id.clone()));
        let (slots, rhythm) = match own.mode {
            Mode::Sun => (LIGHTS.into_iter().filter_map(|light| own.sun_slot(light)).collect(), Some("with the sun".to_owned())),
            Mode::Interval => (pictures().collect(), (own.pictures.len() > 1).then(|| every(&own.interval))),
            Mode::Single => {
                let first = own.single.iter().map(|id| PictureSlot::new(id.clone()));
                (first.chain(pictures().filter(|slot| Some(&slot.picture) != own.single.as_ref())).take(LOOKS).collect(), None)
            }
        };
        let count = count(own.pictures.len(), "picture");
        Thing { name: own.name.clone(), line: rhythm.map_or_else(|| count.clone(), |rhythm| format!("{count}, {rhythm}")), slots }
    };
    bundle.collections.iter().map(thing).collect()
}

/// Nothing was tried yet, so this only says what is wrong with the file.
fn trouble(error: &BundleError) -> String {
    match error {
        BundleError::Damaged => "This file is damaged.".to_owned(),
        BundleError::Io(error) if error.kind() == ErrorKind::NotFound => "The file is gone.".to_owned(),
        BundleError::Io(error) if error.kind() == ErrorKind::PermissionDenied => "Freshcoat may not read this file.".to_owned(),
        BundleError::Io(_) => "The file can't be read.".to_owned(),
        _ => error.to_string(),
    }
}

/// The library as it is on disk.
struct Here<'a> {
    folder: &'a WallpaperFolder,
    pictures: Vec<Picture>,
    collections: Vec<WallpaperCollection>,
}

impl<'a> Here<'a> {
    fn new(folder: &'a WallpaperFolder) -> Self {
        let pictures = folder.all_pictures().into_iter().filter(|picture| picture.deleted_at.is_none()).collect();
        let collections = folder.all_collections().into_iter().filter(|collection| collection.deleted_at.is_none()).collect();
        Self { folder, pictures, collections }
    }

    /// Where all of it is. By the rule of `Bundle::import`: the same thing is here, and its id was taken by then.
    fn place(&self, bundle: &Bundle) -> Option<Route> {
        let mut ids: BTreeMap<&str, &str> = BTreeMap::new();
        for picture in &bundle.pictures {
            if !self.folder.picture_file(&picture.id).exists() {
                return None;
            }
            let is_same =
                |own: &&Picture| own.name == picture.name && own.recipe == picture.recipe && own.counts_as_dark == picture.counts_as_dark;
            let same = self.pictures.iter().find(|own| own.id == picture.id && is_same(own));
            let same = same.or_else(|| self.pictures.iter().find(is_same));
            let same = same?;
            ids.insert(&picture.id, &same.id);
        }
        let own_id = |id: &PictureID| ids.get(id.as_str()).map_or_else(|| id.clone(), |own| (*own).to_owned());
        let same = |collection: &WallpaperCollection| {
            let mut wanted = plain(collection);
            wanted.pictures.iter_mut().chain(&mut wanted.single).chain(&mut wanted.sun.picture).for_each(|id| *id = own_id(id));
            wanted.sun.swaps.values_mut().for_each(|id| *id = own_id(id));
            let own = self.collections.iter().find(|own| plain(own) == wanted);
            own.filter(|_| self.folder.collection_file(&collection.id).exists())
        };
        let own: Vec<_> = bundle.collections.iter().map(same).collect::<Option<_>>()?;
        Some(match &own[..] {
            [] => Route::Library(Section::Pictures),
            [one] => Route::Collection(one.id.clone()),
            _ => Route::Library(Section::Collections),
        })
    }
}

/// Without what says nothing about what it is.
fn plain(collection: &WallpaperCollection) -> WallpaperCollection {
    let never = Date::UNIX_EPOCH;
    WallpaperCollection { id: String::new(), created_at: never, updated_at: never, focus: Vec::new(), ..collection.clone() }
}

pub fn count(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

/// "2 collections and 14 pictures", without the half that is none.
fn both(collections: usize, pictures: usize) -> String {
    match (collections, pictures) {
        (0, pictures) => count(pictures, "picture"),
        (collections, 0) => count(collections, "collection"),
        (collections, pictures) => format!("{} and {}", count(collections, "collection"), count(pictures, "picture")),
    }
}

impl Inside {
    /// "2 collections and 14 pictures, 3 from videos"
    pub fn count(&self) -> String {
        let what = both(self.collections.len(), self.pictures);
        match (self.pictures, self.videos) {
            (0, _) if self.collections.is_empty() => "There is nothing in this file.".to_owned(),
            (_, 0) => what,
            (1, _) => format!("{what} from a video"),
            (_, 1) => format!("{what}, 1 from a video"),
            (_, videos) => format!("{what}, {videos} from videos"),
        }
    }

    /// "Slow Halo, Posters and 3 more"
    pub fn named(&self) -> String {
        let (names, all) =
            if self.collections.is_empty() { (&self.names, self.pictures) } else { (&self.collections, self.collections.len()) };
        let shown = names.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
        if all > 3 { format!("{shown} and {} more", all - 3) } else { shown }
    }
}

/// What an import of several files brought.
#[derive(Default)]
struct Sum {
    pictures: Vec<PictureID>,
    collections: Vec<CollectionID>,
    /// Photos whose video came, by name.
    videos: Vec<String>,
    files: usize,
    failed: usize,
    /// How many of the failed ones got a part of them in.
    partly: usize,
    without_photo: usize,
    unreadable: usize,
    shapes: Vec<Own>,
}

impl Sum {
    fn text(&self) -> String {
        let mut text = match (self.collections.len(), self.pictures.len()) {
            // Of pictures that were here and stood still.
            (0, 0) if !self.videos.is_empty() => format!("Added {}", count(self.videos.len(), "video")),
            (0, 0) if self.failed == self.files => return "None of these files could be added".to_owned(),
            (0, 0) if self.failed == 0 => return "Everything in these files is here already".to_owned(),
            (0, 0) => "Nothing new was added".to_owned(),
            (collections, pictures) => format!("Added {}", both(collections, pictures)),
        };
        let mut add = |n: usize, word: &str, what: &dyn Display| text.push_str(&format!(". {} {what}", count(n, word)));
        if self.failed > 0 {
            add(self.failed, "file", &if self.partly > 0 { "couldn't be added in full" } else { "couldn't be added" });
        } else if self.without_photo > 0 {
            add(self.without_photo, "picture", &if self.without_photo == 1 { "misses its photo" } else { "miss their photos" });
        } else if self.unreadable > 0 {
            add(self.unreadable, "item", &"from a newer Freshcoat stayed out");
        }
        text
    }
}

/// What came in new.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Came {
    pub pictures: Vec<PictureID>,
    pub collections: Vec<CollectionID>,
    /// Shapes and effects that wait for a yes.
    pub shapes: Vec<Own>,
}

/// Adds the files and says once what came, with one Undo for all of it. It goes on without the sheet that asked for it.
pub async fn add_all(files: Vec<PathBuf>, model: &Entity<WallpaperModel>, cx: &mut AsyncApp) -> Came {
    let mut sum = Sum { files: files.len(), ..Sum::default() };
    let is_one = files.len() == 1;
    for file in files {
        let came = model.update(cx, |model, cx| model.import_it(file, cx)).await;
        if !is_one {
            model.update(cx, |model, cx| model.dismiss_notice(cx));
        }
        sum.failed += usize::from(came.is_err());
        let has_some = |came: &Imported| !(came.new_pictures.is_empty() && came.new_collections.is_empty() && came.new_videos.is_empty());
        sum.partly += usize::from(came.as_ref().is_err_and(has_some));
        let (Ok(came) | Err(came)) = came;
        // The others were here before, also when the model hadn't heard of them yet: Undo leaves them alone.
        sum.pictures.extend(came.new_pictures);
        sum.collections.extend(came.new_collections);
        sum.videos.extend(came.new_videos);
        sum.without_photo += came.without_photo;
        sum.unreadable += came.unreadable;
        came.shapes.iter().for_each(|own| {
            if !sum.shapes.contains(own) {
                sum.shapes.push(*own);
            }
        });
    }
    let new = Came { pictures: sum.pictures.clone(), collections: sum.collections.clone(), shapes: sum.shapes.clone() };
    // The model says the same about a single file, with its name.
    if !is_one {
        model.update(cx, |model, cx| tell(sum, model, cx));
    }
    new
}

fn tell(sum: Sum, model: &mut WallpaperModel, cx: &mut Context<WallpaperModel>) {
    let text = sum.text();
    if sum.pictures.is_empty() && sum.collections.is_empty() && sum.videos.is_empty() {
        return if sum.failed > 0 { model.show_problem(text, cx) } else { model.show(text, cx) };
    }
    model.show_with(text, "Undo", cx, move |model, cx| model.take_out_again(&sum.pictures, &sum.collections, &sum.videos, cx));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_is_inside() {
        let names = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
        let one = Inside { pictures: 1, names: names(&["Ember Pour"]), ..Inside::default() };
        assert_eq!((one.count(), one.named()), ("1 picture".into(), "Ember Pour".into()));
        let many = Inside { pictures: 14, collections: names(&["A", "B", "C", "D", "E"]), ..Inside::default() };
        assert_eq!((many.count(), many.named()), ("5 collections and 14 pictures".into(), "A, B, C and 2 more".into()));
        assert_eq!(Inside::default().count(), "There is nothing in this file.");
        let moving = |pictures, videos| Inside { pictures, videos, ..Inside::default() }.count();
        assert_eq!(
            [moving(1, 1), moving(5, 1), moving(5, 2)],
            ["1 picture from a video", "5 pictures, 1 from a video", "5 pictures, 2 from videos"]
        );
    }

    #[test]
    fn a_file_that_cant_be_read_says_why() {
        let folder = std::env::temp_dir().join(format!("freshcoat-strange-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (strange, damaged, gone) = (folder.join("strange.freshcoat"), folder.join("damaged.freshcoat"), folder.join("gone.freshcoat"));
        std::fs::write(&strange, "hello, this is only text").unwrap();
        std::fs::write(&damaged, b"FRESHCOAT\n\xFF\0\0\0\0\0\0\0{").unwrap();
        let brought = look_into(vec![strange, damaged, gone], &WallpaperFolder::new(folder.join("library")));
        let said: Vec<_> = brought.iter().filter_map(|brought| brought.inside.as_ref().err()).collect();
        assert_eq!(said, ["This isn't a Freshcoat file.", "This file is damaged.", "The file is gone."]);
        std::fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn several_files_are_one_sentence() {
        let ids = |n: usize| (0..n).map(|i| i.to_string()).collect::<Vec<_>>();
        let sum = |collections, pictures, failed| Sum {
            pictures: ids(pictures),
            collections: ids(collections),
            files: 3,
            failed,
            ..Sum::default()
        };
        assert_eq!(sum(4, 28, 0).text(), "Added 4 collections and 28 pictures");
        assert_eq!(sum(0, 1, 1).text(), "Added 1 picture. 1 file couldn't be added");
        assert_eq!(sum(0, 0, 3).text(), "None of these files could be added");
        assert_eq!(sum(0, 0, 0).text(), "Everything in these files is here already");
        assert_eq!(sum(0, 0, 1).text(), "Nothing new was added. 1 file couldn't be added");
        assert_eq!(Sum { videos: ids(2), ..sum(0, 0, 0) }.text(), "Added 2 videos");
        assert_eq!(Sum { videos: ids(1), partly: 1, ..sum(0, 0, 3) }.text(), "Added 1 video. 3 files couldn't be added in full");
    }
}

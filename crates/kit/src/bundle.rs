//! Pictures and collections in one file, to give to someone: `Autumn.freshcoat`.
//!
//! ```text
//! "FRESHCOAT\n"           10 bytes
//! length of the header    8 bytes, little-endian
//! header                  JSON: format, pictures, collections, photos (name and size), videos (photo, hash and size)
//! photos, videos          their bytes, one after the other, in the header's order
//! ```
//!
//! Format 2 is a file with videos in it, the loops of photos that move. Without any it is format 1. Pictures with a shape from a
//! file have its text in `shapes`, and how they looked in `last` as one of the photos. An older version leaves both alone.
//!
//! The file can come from anyone, so nothing in it is believed: sizes are checked against the file, photos against their
//! hash, names must be plain file names and settings are brought back into range.

mod parts;
mod shapes;
mod tidy;

use crate::{
    CollectionID, Date, Own, PictureID,
    collection::WallpaperCollection,
    folder::{WallpaperFolder, is_plain_name},
    json, new_id,
    photo_base::PhotoBaseSource,
    photos::photos_turn,
    picture::Picture,
    plain::seen,
};
use parts::{Part, Staged, is_photo_name};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use shapes::ShapeEntry;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    fs::{self, File},
    io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    path::Path,
};
use tidy::{tidy, tidy_collection, with_pictures};

pub const EXTENSION: &str = "freshcoat";

const MAGIC: &[u8; 10] = b"FRESHCOAT\n";
const START: u64 = MAGIC.len() as u64 + 8;
const FORMAT: u32 = 1;
const WITH_VIDEOS: u32 = 2;
const MAX_HEADER: u64 = 16 << 20;
const MAX_DOCUMENTS: usize = 20_000;
const MAX_LAYERS: usize = 64;
const MAX_TEXT: usize = 2_000;
const MAX_NAME: usize = 200;

#[derive(Debug)]
pub enum BundleError {
    NotABundle,
    Damaged,
    Newer,
    TooLarge,
    Io(io::Error),
}

impl fmt::Display for BundleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotABundle => f.write_str("This isn't a Freshcoat file."),
            Self::Damaged => f.write_str("This file is damaged. Nothing was added."),
            Self::Newer => f.write_str("This file was made by a newer Freshcoat."),
            Self::TooLarge => f.write_str("This is too much for one file."),
            Self::Io(error) => write!(f, "The file couldn't be read or written: {error}"),
        }
    }
}

impl std::error::Error for BundleError {}

impl From<io::Error> for BundleError {
    fn from(error: io::Error) -> Self {
        if error.kind() == io::ErrorKind::UnexpectedEof { Self::Damaged } else { Self::Io(error) }
    }
}

#[derive(Serialize, Deserialize)]
struct PhotoEntry {
    name: String,
    size: u64,
}

impl PhotoEntry {
    fn of(photo: &Part) -> Self {
        Self { name: photo.photo.clone(), size: photo.size }
    }
}

#[derive(Serialize, Deserialize)]
struct VideoEntry {
    /// The name of the photo it belongs to.
    photo: String,
    sha256: String,
    size: u64,
}

#[derive(Serialize)]
struct Header<'a> {
    format: u32,
    pictures: &'a [Picture],
    collections: &'a [WallpaperCollection],
    photos: Vec<PhotoEntry>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    videos: Vec<VideoEntry>,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    shapes: &'a [ShapeEntry],
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    last: &'a BTreeMap<PictureID, String>,
}

#[derive(Deserialize)]
struct RawHeader {
    #[serde(default)]
    pictures: Vec<Value>,
    #[serde(default)]
    collections: Vec<Value>,
    #[serde(default)]
    photos: Vec<PhotoEntry>,
    #[serde(default)]
    videos: Vec<VideoEntry>,
    #[serde(default)]
    shapes: Vec<Value>,
    #[serde(default)]
    last: BTreeMap<PictureID, String>,
}

/// What goes into a file, or what one holds.
#[derive(Clone, Debug, Default)]
pub struct Bundle {
    pub pictures: Vec<Picture>,
    pub collections: Vec<WallpaperCollection>,
    /// Documents in the file that this version can't read.
    pub unreadable: usize,
    photos: Vec<Part>,
    videos: Vec<Part>,
    shapes: Vec<ShapeEntry>,
    /// How pictures with one of them looked, and which picture has which.
    stills: Vec<Part>,
    last: BTreeMap<PictureID, String>,
    /// The name of the file it was read from.
    from: String,
}

/// What an import did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Imported {
    /// The ids they have here, in the file's order.
    pub pictures: Vec<PictureID>,
    pub collections: Vec<CollectionID>,
    /// The ones of them that weren't here before.
    pub new_pictures: Vec<PictureID>,
    pub new_collections: Vec<CollectionID>,
    /// Pictures and collections that were here already, just as they are in the file.
    pub known: usize,
    /// How many got a new id, because something else has theirs.
    pub renumbered: usize,
    /// Added pictures whose photo is neither in the file nor here.
    pub without_photo: usize,
    pub unreadable: usize,
    /// The photos that got their video from the file, by name.
    pub new_videos: Vec<String>,
    /// Shapes and effects in the file that wait for a yes.
    pub shapes: Vec<Own>,
}

impl Bundle {
    /// The chosen pictures, the chosen collections with everything they show, and the photos all of them use.
    /// Deleted ones are left out.
    pub fn gather(folder: &WallpaperFolder, pictures: &[PictureID], collections: &[CollectionID]) -> Self {
        let mut library: BTreeMap<PictureID, Picture> =
            folder.all_pictures().into_iter().filter(|p| p.deleted_at.is_none()).map(|p| (p.id.clone(), p)).collect();
        let shelf: BTreeMap<CollectionID, WallpaperCollection> =
            folder.all_collections().into_iter().filter(|c| c.deleted_at.is_none()).map(|c| (c.id.clone(), c)).collect();
        let mut bundle = Self::default();
        let mut chosen = BTreeSet::new();
        for collection in collections.iter().filter(|id| chosen.insert((*id).clone())).filter_map(|id| shelf.get(id)) {
            let mut whole = with_pictures(collection, |id| library.contains_key(id).then(|| id.to_owned()));
            // The names of someone's Focus modes are nobody else's business.
            whole.focus.clear();
            bundle.collections.push(whole);
        }
        let shown: Vec<PictureID> = bundle.collections.iter().flat_map(uses).collect();
        bundle.pictures = pictures.iter().chain(&shown).filter_map(|id| library.remove(id)).collect();
        let names: BTreeSet<&str> = bundle.pictures.iter().filter_map(photo_name).filter(|name| is_photo_name(name)).collect();
        for name in names {
            let Some(file) = folder.photo_file(name) else { continue };
            let Ok(size) = file.metadata().map(|found| found.len()) else { continue };
            let photo = Part::photo(name.to_owned(), size, &file, 0);
            // The same bytes under two names have one loop.
            if !bundle.videos.iter().any(|video| video.hash() == photo.hash()) {
                bundle.videos.extend(Part::loop_of(&photo, folder));
            }
            bundle.photos.push(photo);
        }
        bundle.gather_shapes(folder);
        bundle
    }

    /// In the order in which their bytes are in the file.
    fn parts(&self) -> impl Iterator<Item = &Part> {
        self.photos.iter().chain(&self.stills).chain(&self.videos)
    }

    pub fn is_empty(&self) -> bool {
        self.pictures.is_empty() && self.collections.is_empty()
    }

    pub fn photo_count(&self) -> usize {
        self.photos.len()
    }

    /// Roughly what the file takes.
    pub fn bytes(&self) -> u64 {
        self.parts().map(|part| part.size).sum()
    }

    /// How many of the photos move.
    pub fn video_count(&self) -> usize {
        self.videos.len()
    }

    /// How many of the videos in it this library doesn't have.
    pub fn new_videos(&self, folder: &WallpaperFolder) -> usize {
        self.videos.iter().filter(|video| !video.place(folder).exists()).count()
    }

    /// Writes the file, or leaves what was there as it was.
    pub fn write(&self, to: &Path) -> Result<(), BundleError> {
        if !self.parts().all(Part::fits) {
            return Err(BundleError::TooLarge);
        }
        let entry = |(video, sha256): (&Part, String)| VideoEntry { photo: video.photo.clone(), sha256, size: video.size };
        let header = |hashes: Vec<String>| {
            json::to_vec(&Header {
                format: if self.videos.is_empty() { FORMAT } else { WITH_VIDEOS },
                pictures: &self.pictures,
                collections: &self.collections,
                photos: self.photos.iter().chain(&self.stills).map(PhotoEntry::of).collect(),
                videos: self.videos.iter().zip(hashes).map(entry).collect(),
                shapes: &self.shapes,
                last: &self.last,
            })
            .map_err(io::Error::from)
        };
        // A loop isn't named after its bytes, and reading all of them twice takes long: their hashes are filled in at the end.
        let unknown = header(vec!["0".repeat(64); self.videos.len()])?;
        let documents = self.pictures.len().max(self.collections.len());
        if unknown.len() as u64 > MAX_HEADER || documents > MAX_DOCUMENTS {
            return Err(BundleError::TooLarge);
        }
        let beside = to.with_extension(format!("{}.tmp", new_id()));
        let write = || -> Result<(), BundleError> {
            let mut out = BufWriter::new(File::create(&beside)?);
            out.write_all(MAGIC)?;
            out.write_all(&(unknown.len() as u64).to_le_bytes())?;
            out.write_all(&unknown)?;
            for photo in self.photos.iter().chain(&self.stills) {
                photo.copy(&mut out)?;
            }
            let hashes = self.videos.iter().map(|video| video.copy(&mut out)).collect::<Result<Vec<_>, _>>()?;
            if !hashes.is_empty() {
                out.seek(SeekFrom::Start(START))?;
                out.write_all(&header(hashes)?)?;
            }
            out.into_inner().map_err(|error| error.into_error())?.sync_all()?;
            Ok(fs::rename(&beside, to)?)
        };
        write().inspect_err(|_| {
            let _ = fs::remove_file(&beside);
        })
    }

    /// Reads what is in a file, without its photos: cheap enough to say what an import would bring.
    pub fn read(file: &Path) -> Result<Self, BundleError> {
        let mut input = BufReader::new(File::open(file)?);
        let length = input.get_ref().metadata()?.len();
        let mut magic = [0; MAGIC.len()];
        input.read_exact(&mut magic).map_err(|_| BundleError::NotABundle)?;
        if magic != *MAGIC {
            return Err(BundleError::NotABundle);
        }
        let mut size = [0; 8];
        input.read_exact(&mut size)?;
        let size = u64::from_le_bytes(size);
        if size > MAX_HEADER || size > length.saturating_sub(START) {
            return Err(BundleError::Damaged);
        }
        let mut header = Vec::new();
        input.take(size).read_to_end(&mut header)?;
        let header: Value = json::from_slice(&header).map_err(|_| BundleError::Damaged)?;
        match header.get("format").and_then(Value::as_u64) {
            Some(format) if format == u64::from(FORMAT) || format == u64::from(WITH_VIDEOS) => {}
            Some(format) if format > u64::from(WITH_VIDEOS) => return Err(BundleError::Newer),
            _ => return Err(BundleError::Damaged),
        }
        let raw = RawHeader::deserialize(header).map_err(|_| BundleError::Damaged)?;
        let most = [raw.pictures.len(), raw.collections.len(), raw.photos.len(), raw.videos.len()].into_iter().max();
        if most > Some(MAX_DOCUMENTS) {
            return Err(BundleError::Damaged);
        }

        let from = seen(&file.file_name().unwrap_or_default().to_string_lossy()).chars().take(MAX_NAME).collect();
        let mut bundle = Self { from, ..Self::default() };
        let mut offset = START + size;
        let mut names = BTreeSet::new();
        for PhotoEntry { name, size } in raw.photos {
            if !is_photo_name(&name) || !names.insert(name.clone()) {
                return Err(BundleError::Damaged);
            }
            let photo = Part::photo(name, size, file, offset);
            offset = photo.end().ok_or(BundleError::Damaged)?;
            bundle.photos.push(photo);
        }
        let mut moving = BTreeSet::new();
        for VideoEntry { photo, sha256, size } in raw.videos {
            let video = Part::video(photo, Some(sha256), size, file, offset);
            if !names.contains(&video.photo) || !moving.insert(video.hash().to_owned()) {
                return Err(BundleError::Damaged);
            }
            offset = video.end().ok_or(BundleError::Damaged)?;
            bundle.videos.push(video);
        }
        if offset != length {
            return Err(BundleError::Damaged);
        }
        let mut ids = BTreeSet::new();
        for picture in raw.pictures {
            match Picture::deserialize(picture) {
                Ok(picture) if !is_plain_name(&picture.id) => return Err(BundleError::Damaged),
                Ok(picture) if picture.deleted_at.is_some() || !ids.insert(picture.id.clone()) => {}
                Ok(picture) => bundle.pictures.push(tidy(&picture)),
                Err(_) => bundle.unreadable += 1,
            }
        }
        let mut shelves = BTreeSet::new();
        for collection in raw.collections {
            match WallpaperCollection::deserialize(collection) {
                Ok(collection) if !is_plain_name(&collection.id) => return Err(BundleError::Damaged),
                Ok(collection) if collection.deleted_at.is_some() || !shelves.insert(collection.id.clone()) => {}
                Ok(collection) => {
                    let own = with_pictures(&collection, |id| ids.contains(id).then(|| id.to_owned()));
                    bundle.collections.push(tidy_collection(own));
                }
                Err(_) => bundle.unreadable += 1,
            }
        }
        bundle.read_shapes(raw.shapes, raw.last);
        // Those of pictures that stay out would only be counted.
        let used: BTreeSet<&str> = bundle.pictures.iter().filter_map(photo_name).collect();
        bundle.photos.retain(|photo| used.contains(photo.photo.as_str()));
        bundle.videos.retain(|video| used.contains(video.photo.as_str()));
        Ok(bundle)
    }

    /// Writes the photos of some of its pictures into a folder of their own, to draw them before anybody has said yes.
    pub fn lay_photos(&self, of: &[&Picture], folder: &WallpaperFolder) -> Result<(), BundleError> {
        let names: BTreeSet<&str> = of.iter().filter_map(|picture| photo_name(picture)).collect();
        fs::create_dir_all(folder.photos())?;
        for photo in self.photos.iter().filter(|photo| names.contains(photo.photo.as_str())) {
            photo.copy(&mut fs::File::create(photo.place(folder))?)?;
        }
        self.lay_stills(of, folder)
    }

    /// Adds everything to the library. Nothing there is ever changed: what is here already stays, and something else
    /// under the same id makes the newcomer take a new one. All photos are checked before the first document is written.
    pub fn import(&self, folder: &WallpaperFolder) -> Result<Imported, BundleError> {
        let mut done = Imported::default();
        self.import_into(folder, &mut done).map(|()| done)
    }

    /// `import`, for a caller that has to know what came in before it failed: `done` says so either way.
    pub fn import_into(&self, folder: &WallpaperFolder, done: &mut Imported) -> Result<(), BundleError> {
        *done = Imported { unreadable: self.unreadable, ..Imported::default() };
        {
            let _turn = photos_turn();
            folder.want_photos(&self.pictures.iter().filter_map(photo_name).collect());
        }
        let mut staged = Staged::default();
        for part in self.photos.iter().chain(&self.videos) {
            staged.add(part, folder)?;
        }
        for still in &self.stills {
            staged.add_still(still, folder)?;
        }
        let _turn = photos_turn();
        let mut own = self.clone();
        own.settle(folder);
        let shapes = |done: &mut Imported| own.add_shapes(&staged, folder, done);
        let worked = shapes(done).and_then(|()| staged.keep(folder)).and_then(|()| own.add_documents(folder, done));
        if worked.is_err() {
            staged.take_back(folder);
        }
        done.new_videos = staged.videos();
        worked
    }

    fn add_documents(&self, folder: &WallpaperFolder, done: &mut Imported) -> Result<(), BundleError> {
        let mut here: Vec<Picture> = folder.all_pictures().into_iter().filter(|p| p.deleted_at.is_none()).map(|p| tidy(&p)).collect();
        let mut ids: BTreeMap<&str, PictureID> = BTreeMap::new();
        for picture in &self.pictures {
            if let Some(known) =
                place(&here, |p| &p.id, &picture.id, |p| same_picture(p, picture), folder.picture_file(&picture.id).exists())
            {
                done.known += 1;
                done.pictures.push(known.clone());
                ids.insert(&picture.id, known);
                continue;
            }
            let mut own = picture.clone();
            if folder.picture_file(&own.id).exists() {
                renumber(&mut own.id, &mut own.created_at, &mut own.updated_at);
                done.renumbered += 1;
            }
            done.without_photo += usize::from(photo_name(&own).is_some_and(|name| folder.photo_file(name).is_none()));
            folder.save_picture(&own)?;
            ids.insert(&picture.id, own.id.clone());
            done.pictures.push(own.id.clone());
            done.new_pictures.push(own.id.clone());
            here.push(own);
        }

        let live: BTreeSet<&str> = here.iter().map(|picture| picture.id.as_str()).collect();
        let mut shelves: Vec<WallpaperCollection> = folder.all_collections().into_iter().filter(|c| c.deleted_at.is_none()).collect();
        // Pictures that are gone here can't be in the file either.
        shelves.iter_mut().for_each(|c| *c = tidy_collection(with_pictures(c, |id| live.contains(id).then(|| id.to_owned()))));
        for collection in &self.collections {
            let mut own = with_pictures(collection, |id| ids.get(id).cloned());
            let is_taken = folder.collection_file(&own.id).exists();
            if let Some(known) = place(&shelves, |c| &c.id, &own.id, |c| same_collection(c, &own), is_taken) {
                done.known += 1;
                done.collections.push(known);
                continue;
            }
            if is_taken {
                renumber(&mut own.id, &mut own.created_at, &mut own.updated_at);
                done.renumbered += 1;
            }
            folder.save_collection(&own)?;
            done.collections.push(own.id.clone());
            done.new_collections.push(own.id.clone());
            shelves.push(own);
        }
        Ok(())
    }
}

/// The id something has here already: its own, or the one it got when the same file was imported before.
fn place<T>(here: &[T], id: impl Fn(&T) -> &String, wanted: &str, is_same: impl Fn(&T) -> bool, is_taken: bool) -> Option<String> {
    if !is_taken {
        return None;
    }
    let own = here.iter().find(|item| id(item) == wanted && is_same(item));
    own.or_else(|| here.iter().find(|item| is_same(item))).map(|item| id(item).clone())
}

fn renumber(id: &mut String, created: &mut Date, updated: &mut Date) {
    *id = new_id();
    *created = crate::now();
    *updated = *created;
}

/// When it was made or changed says nothing about what it is, and exported ones come without their Focus rules.
fn same_picture(a: &Picture, b: &Picture) -> bool {
    a.name == b.name && a.recipe == b.recipe && a.counts_as_dark == b.counts_as_dark
}

fn same_collection(a: &WallpaperCollection, b: &WallpaperCollection) -> bool {
    let plain = |c: &WallpaperCollection| WallpaperCollection {
        id: String::new(),
        created_at: Date::UNIX_EPOCH,
        updated_at: Date::UNIX_EPOCH,
        focus: Vec::new(),
        ..c.clone()
    };
    plain(a) == plain(b)
}

fn photo_name(picture: &Picture) -> Option<&str> {
    match &picture.recipe.photo()?.source {
        PhotoBaseSource::File(name) => Some(name),
        PhotoBaseSource::Mac(_) => None,
    }
}

/// Every picture a collection names, in any mode.
fn uses(collection: &WallpaperCollection) -> Vec<PictureID> {
    let mut all = collection.pictures.clone();
    all.extend(collection.single.iter().chain(&collection.sun.picture).chain(collection.sun.swaps.values()).cloned());
    all.extend(collection.focus.iter().map(|rule| rule.picture.clone()));
    all
}

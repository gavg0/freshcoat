//! The library's `Shapes` folder. Anybody may put anything into it, so only plain files of a sensible size are read.

use std::{fs, io, io::Read, path::Path, time::SystemTime};

use serde::{Deserialize, Serialize};

use super::{Mistake, Own, OwnFile, stamp};
use crate::{WallpaperFolder, folder::write_atomic};

/// What stands in one file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShapeFile {
    /// The file's name without its end.
    pub id: String,
    pub text: Result<String, Mistake>,
}

/// The version of a file that worked last.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeptShape {
    pub text: String,
    /// `OwnFile::limit`.
    pub limit: u32,
    /// `OwnFile::weight`.
    #[serde(default)]
    weight: f32,
    /// It was put aside, and why. It comes back with another text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rests: Option<Mistake>,
    /// An agent wrote it, not the person.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_agent: bool,
    /// `KeptShape::TRIAL` of whoever tried it.
    trial: u32,
}

impl KeptShape {
    /// Goes up when what a file has to pass becomes stricter: then all of them are tried once more.
    const TRIAL: u32 = 1;

    pub fn of(file: &OwnFile) -> Self {
        Self { text: file.text.clone(), limit: file.limit, weight: file.weight, rests: None, by_agent: false, trial: Self::TRIAL }
    }

    /// Somebody has to try it before it is used.
    pub fn untried(text: impl Into<String>) -> Self {
        Self { text: text.into(), limit: super::LIMIT, weight: 0.0, rests: None, by_agent: false, trial: 0 }
    }

    pub fn by_agent(self) -> Self {
        Self { by_agent: true, ..self }
    }

    pub fn put_aside(self, why: Mistake) -> Self {
        Self { rests: Some(why), ..self }
    }

    /// Why this text isn't used, although it works.
    pub fn rests(&self, text: &str) -> Option<&Mistake> {
        self.rests.as_ref().filter(|_| self.text == text)
    }

    pub fn file(&self, id: &str) -> Option<OwnFile> {
        let mut file = OwnFile::read(id, &self.text).ok().filter(|_| self.trial == Self::TRIAL && self.rests.is_none())?;
        (file.limit, file.weight) = (self.limit.min(super::LIMIT), self.weight);
        Some(file)
    }
}

const ENDING: &str = "metal";

impl WallpaperFolder {
    /// More would only slow down the start and the trays.
    pub const MOST_SHAPES: usize = 200;

    pub fn shape_file(&self, id: &str) -> std::path::PathBuf {
        self.shapes().join(format!("{id}.{ENDING}"))
    }

    /// Every shape file there is, by name.
    pub fn shape_files(&self) -> Vec<ShapeFile> {
        let Ok(entries) = fs::read_dir(self.shapes()) else { return Vec::new() };
        let is_one = |path: &Path| path.extension().is_some_and(|ending| ending == ENDING);
        let mut files: Vec<_> = entries.flatten().map(|entry| entry.path()).filter(|path| is_one(path)).collect();
        files.sort();
        let named = |path: &Path| path.file_stem().and_then(|name| name.to_str()).filter(|name| !name.starts_with('.')).map(str::to_owned);
        files.iter().filter_map(|path| Some(ShapeFile { id: named(path)?, text: read(path) })).take(Self::MOST_SHAPES).collect()
    }

    pub fn save_shape(&self, id: &str, text: &str) -> io::Result<()> {
        write_atomic(&self.shape_file(checked(id)?), text.as_bytes())
    }

    /// What somebody wrote before an agent changed it. They find it in Finder, and nothing draws with it.
    pub fn shape_file_before(&self, id: &str) -> std::path::PathBuf {
        self.shapes().join("Before").join(format!("{id}.{ENDING}"))
    }

    pub fn save_shape_before(&self, id: &str, text: &str) -> io::Result<()> {
        write_atomic(&self.shape_file_before(checked(id)?), text.as_bytes())
    }

    /// The text stays in `kept`.
    pub fn remove_shape(&self, id: &str) -> io::Result<()> {
        fs::remove_file(self.shape_file(checked(id)?))
    }

    fn kept_shape_file(&self, id: &str) -> std::path::PathBuf {
        self.kept_shapes().join(format!("{id}.json"))
    }

    pub fn kept_shape(&self, id: &str) -> Option<KeptShape> {
        self.read(&self.kept_shape_file(checked(id).ok()?))
    }

    pub fn keep_shape(&self, id: &str, kept: &KeptShape) -> io::Result<()> {
        self.write(kept, &self.kept_shape_file(checked(id)?))
    }

    /// The shapes to begin with, before any file is looked at closer: what worked last, for every file that is still there. And
    /// those whose file is gone or put aside, as they were.
    pub fn kept_shapes_here(&self) -> (Vec<OwnFile>, Vec<(Own, u64)>) {
        let ids = crate::folder::documents(&self.kept_shapes());
        let ids = ids.iter().filter_map(|file| file.file_stem()?.to_str());
        let (mut here, mut gone) = (Vec::new(), Vec::new());
        for id in ids {
            let (Some(own), Some(kept)) = (Own::checked(id), self.kept_shape(id)) else { continue };
            if !self.shape_file(id).is_file() || kept.rests.is_some() {
                gone.push((own, stamp(&kept.text)));
            } else if let Some(file) = kept.file(id).filter(|_| here.len() < Self::MOST_SHAPES) {
                here.push(file);
            }
        }
        (here, gone)
    }

    /// Whether no file has this name, here, among those that were here, and among those that wait.
    pub fn is_free_shape_id(&self, id: &str) -> bool {
        ![self.shape_file(id), self.kept_shape_file(id), self.waiting_shape_file(id)].iter().any(|file| file.exists())
    }

    /// A name for a new shape that is free.
    pub fn free_shape_id(&self, title: &str) -> String {
        self.free_shape_id_but(title, |_| false)
    }

    /// The same, and not one that somebody else has in mind.
    pub fn free_shape_id_but(&self, title: &str, is_taken: impl Fn(&str) -> bool) -> String {
        let id = Own::id_for(title);
        let is_free = |id: &String| !is_taken(id) && self.is_free_shape_id(id);
        (1..).map(|n| if n == 1 { id.clone() } else { format!("{id}-{n}") }).find(is_free).unwrap_or(id)
    }

    /// The text that draws with this name right now, or did last, or waits to. For whoever takes it along to somebody else.
    pub fn shape_to_go(&self, id: &str) -> Option<String> {
        let kept = self.kept_shape(id).map(|kept| kept.text);
        let there = || self.shape_files().into_iter().find(|file| file.id == id)?.text.ok();
        kept.or_else(there).or_else(|| self.waiting_shape(id).map(|waiting| waiting.text))
    }

    /// Lets go of pictures of how something looked last that nobody has asked for since `before`. `names` are still needed.
    pub fn sweep_last_drawn(&self, names: &std::collections::HashSet<String>, before: SystemTime) {
        let Some(folder) = self.last_drawn("x").parent().map(Path::to_owned) else { return };
        let Ok(entries) = fs::read_dir(folder) else { return };
        for path in entries.flatten().map(|entry| entry.path()) {
            let is_needed = path.file_stem().and_then(|name| name.to_str()).is_none_or(|name| names.contains(name));
            let is_old = path.metadata().and_then(|about| about.modified()).is_ok_and(|changed| changed < before);
            if !is_needed && is_old && path.extension().is_some_and(|ending| ending == "heic") {
                let _ = fs::remove_file(path);
            }
        }
    }
}

pub(super) fn checked(id: &str) -> io::Result<&str> {
    Own::checked(id).map(|_| id).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, format!("Not a name for a shape: {id:?}")))
}

/// Not a folder, no way to somewhere else, and nothing that never ends.
fn read(path: &Path) -> Result<String, Mistake> {
    let about = path.symlink_metadata().map_err(|error| Mistake::whole(format!("It can't be read: {error}")))?;
    if !about.is_file() {
        return Err(Mistake::whole("Only a plain file can be a shape."));
    }
    let too_large = || Mistake::whole("A shape file can have up to 64 KB.");
    if about.len() > OwnFile::MOST_BYTES as u64 {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    let opened = fs::File::open(path).and_then(|file| file.take(OwnFile::MOST_BYTES as u64 + 1).read_to_end(&mut bytes));
    opened.map_err(|error| Mistake::whole(format!("It can't be read: {error}")))?;
    if bytes.len() > OwnFile::MOST_BYTES {
        return Err(too_large());
    }
    String::from_utf8(bytes).map_err(|_| Mistake::whole("It isn't plain text."))
}

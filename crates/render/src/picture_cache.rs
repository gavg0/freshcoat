use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_channel::{Receiver, Sender};
use freshcoat_kit::{Layer, PixelSize, Recipe, WallpaperFolder, json};
use sha2::{Digest, Sha256};

use crate::{Bitmap, Cancel, DrawingFiles, Drawn, PhotoShelf, Quality, RenderError, WallpaperRenderer};

/// Drawn pictures, so nothing is drawn twice: thumbnails in memory and in Caches, display-sized files next to the library.
/// Its functions block; `PicturePool` calls them on its own threads.
pub struct PictureCache {
    pub shelf: Arc<PhotoShelf>,
    pub renderer: Arc<WallpaperRenderer>,
    thumbnails: PathBuf,
    memory: Mutex<Memory>,
    /// Who else holds pictures and lets go of them when this does.
    listeners: Mutex<Vec<Sender<()>>>,
}

impl PictureCache {
    /// For the small ones that are asked for again and again. What is shown moves out of here with `hand_over`.
    pub const MEMORY_LIMIT: usize = 16 * 1_048_576;

    pub fn new(shelf: Arc<PhotoShelf>, renderer: Arc<WallpaperRenderer>, thumbnails: PathBuf) -> Self {
        Self { shelf, renderer, thumbnails, memory: Mutex::new(Memory::new(Self::MEMORY_LIMIT)), listeners: Mutex::default() }
    }

    /// Names a drawing by everything that changes it.
    pub fn key(recipe: &Recipe, size: PixelSize) -> String {
        let mut plain = recipe.clone();
        // Layer ids and hidden layers don't change the picture.
        let shown = std::mem::take(&mut plain.layers).into_iter().filter(|layer| layer.is_on);
        plain.layers = shown.map(|layer| Layer { id: Default::default(), ..layer }).collect();
        let mut data = json::to_vec(&plain).unwrap_or_default();
        data.extend(plain.own().flat_map(|own| own.stamp().to_be_bytes()));
        data.extend(format!("|{}x{}|{}", size.width, size.height, WallpaperRenderer::VERSION).bytes());
        Sha256::digest(&data).iter().take(16).map(|byte| format!("{byte:02x}")).collect()
    }

    // Thumbnails ------------------------------------------------------------------------------------------------

    /// The thumbnail if it is in memory. Cheap enough to ask while drawing a page.
    pub fn known(&self, recipe: &Recipe, size: PixelSize) -> Option<Drawn> {
        self.known_key(&Self::key(recipe, size))
    }

    /// The same for a name made with `key`.
    pub fn known_key(&self, key: &str) -> Option<Drawn> {
        self.memory().get(key)
    }

    /// Whoever shows it has a copy of the pixels and keeps that, so this one goes.
    pub fn hand_over(&self, key: &str) {
        self.memory().remove(key);
    }

    /// Draws it, or reads it from the last time. Pass `keep` false for pictures that are only looked at once.
    pub fn thumbnail(&self, recipe: &Recipe, size: PixelSize, keep: bool, cancel: &Cancel) -> Result<Drawn, RenderError> {
        let key = Self::key(recipe, size);
        if let Some(there) = self.known_key(&key) {
            return Ok(there);
        }
        if let Some(stored) = keep.then(|| self.stored(&key)).flatten() {
            return Ok(stored);
        }
        self.draw(&key, recipe, size, keep, cancel)
    }

    /// A picture that was in memory before, from disk. It doesn't stay in memory here.
    pub fn read_again(&self, key: &str) -> Option<Drawn> {
        let file = self.thumbnail_file(key);
        let drawn = Bitmap::read(&file)?.drawn().ok()?;
        DrawingFiles::mark_used(&file);
        Some(drawn)
    }

    /// From disk, and from now on in memory.
    pub(crate) fn stored(&self, key: &str) -> Option<Drawn> {
        let drawn = self.read_again(key)?;
        self.memory().insert(key, drawn.clone());
        Some(drawn)
    }

    pub(crate) fn draw(&self, key: &str, recipe: &Recipe, size: PixelSize, keep: bool, cancel: &Cancel) -> Result<Drawn, RenderError> {
        let picture = self.renderer.image(recipe, size, Quality::Full, &*self.shelf, cancel)?;
        let drawn = picture.drawn()?;
        self.memory().insert(key, drawn.clone());
        if keep {
            // Without a file it is only drawn again next time.
            let _ = picture.write(&self.thumbnail_file(key), 0.86);
        }
        Ok(drawn)
    }

    fn thumbnail_file(&self, key: &str) -> PathBuf {
        self.thumbnails.join(format!("{key}.heic"))
    }

    /// Lets go of every picture in memory. The thumbnails on disk bring them back.
    pub fn empty_memory(&self) {
        self.memory().clear();
        self.renderer.release_photos();
        let mut listeners = self.listeners.lock().unwrap_or_else(PoisonError::into_inner);
        listeners.retain(|listener| !matches!(listener.try_send(()), Err(error) if error.is_closed()));
    }

    /// Says when `empty_memory` was called.
    pub fn emptied(&self) -> Receiver<()> {
        let (tell, heard) = async_channel::bounded(1);
        self.listeners.lock().unwrap_or_else(PoisonError::into_inner).push(tell);
        heard
    }

    pub fn memory_bytes(&self) -> usize {
        self.memory().bytes
    }

    fn memory(&self) -> MutexGuard<'_, Memory> {
        self.memory.lock().unwrap_or_else(PoisonError::into_inner)
    }

    // Display files ---------------------------------------------------------------------------------------------

    /// The picture as a file at a display's exact pixels, drawn if it isn't there yet.
    pub fn desktop_file(
        &self,
        recipe: &Recipe,
        size: PixelSize,
        folder: &WallpaperFolder,
        cancel: &Cancel,
    ) -> Result<PathBuf, RenderError> {
        let file = folder.desktop().join(format!("{}.heic", Self::key(recipe, size)));
        if file.exists() {
            DrawingFiles::mark_used(&file);
            return Ok(file);
        }
        self.renderer.image(recipe, size, Quality::Full, &*self.shelf, cancel)?.write(&file, 0.94)?;
        Ok(file)
    }

    /// Removes the drawings that weren't used the longest, down to `DrawingFiles::DESKTOP_LIMIT`. They can always be drawn
    /// again. `keeping` holds file names, because macOS hands paths back with links resolved.
    pub fn trim_desktop(folder: &WallpaperFolder, keeping: &HashSet<String>) {
        DrawingFiles::trim(&folder.desktop(), keeping, DrawingFiles::DESKTOP_LIMIT);
    }

    /// The same for thumbnails.
    pub fn trim_thumbnails(&self) {
        DrawingFiles::trim(&self.thumbnails, &HashSet::new(), DrawingFiles::THUMBNAIL_LIMIT);
    }

    pub fn thumbnails(&self) -> &Path {
        &self.thumbnails
    }
}

/// The pictures looked at last, up to a number of bytes.
struct Memory {
    limit: usize,
    bytes: usize,
    turn: u64,
    pictures: HashMap<String, (Drawn, u64)>,
}

impl Memory {
    fn new(limit: usize) -> Self {
        Self { limit, bytes: 0, turn: 0, pictures: HashMap::new() }
    }

    fn get(&mut self, key: &str) -> Option<Drawn> {
        self.turn += 1;
        let (drawn, used) = self.pictures.get_mut(key)?;
        *used = self.turn;
        Some(drawn.clone())
    }

    fn insert(&mut self, key: &str, drawn: Drawn) {
        // Whoever asked for a large one holds it, and here it would push out everything else.
        if drawn.bytes() > self.limit / 2 {
            return self.remove(key);
        }
        self.turn += 1;
        self.bytes += drawn.bytes();
        if let Some((old, _)) = self.pictures.insert(key.to_owned(), (drawn, self.turn)) {
            self.bytes -= old.bytes();
        }
        while self.bytes > self.limit {
            let Some(oldest) = self.pictures.iter().min_by_key(|(_, (_, used))| *used).map(|(key, _)| key.clone()) else { return };
            self.remove(&oldest);
        }
    }

    fn remove(&mut self, key: &str) {
        if let Some((gone, _)) = self.pictures.remove(key) {
            self.bytes -= gone.bytes();
        }
    }

    fn clear(&mut self) {
        self.pictures.clear();
        self.bytes = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(bytes: usize) -> Drawn {
        Drawn::new(bytes / 4, 1, vec![0; bytes].into())
    }

    #[test]
    fn the_picture_not_looked_at_the_longest_goes_first() {
        let mut memory = Memory::new(100);
        memory.insert("a", drawn(40));
        memory.insert("b", drawn(40));
        assert!(memory.get("a").is_some());
        memory.insert("c", drawn(40));
        assert!(memory.get("b").is_none() && memory.get("a").is_some() && memory.get("c").is_some());
        assert_eq!(memory.bytes, 80);
        memory.insert("c", drawn(8));
        assert_eq!(memory.bytes, 48);
        // A large one doesn't push out the others.
        memory.insert("huge", drawn(400));
        assert!(memory.get("huge").is_none());
        assert_eq!(memory.bytes, 48);
        memory.clear();
        assert_eq!(memory.bytes, 0);
    }
}

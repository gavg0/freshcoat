//! Pictures as normal images, for other apps: into a file, onto the clipboard, or dragged out of the window.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant, SystemTime},
};

use freshcoat_desktop::{OpenKind, OpenPanel, RealMac, reveal, save_panel};
use freshcoat_kit::{PictureID, PictureSlot, PixelSize, Recipe};
use freshcoat_render::{Bitmap, Cancel, ImageFormat, PictureCache, Quality};
use gpui::{ClipboardItem, Context, Image, Task};

use super::{WallpaperModel, coming::QUIET, exchange::file_name, photos::count};

/// Nobody has a smaller screen for long.
const LEAST: u32 = 3840;
/// Of a HEIC or JPEG. A PNG keeps everything.
const QUALITY: f64 = 0.95;
const ENDINGS: [&str; 3] = ["png", "jpg", "heic"];
/// What was dragged out stays as long as another app may still read it.
const DAY: Duration = Duration::from_secs(24 * 3600);

/// A picture on its way out.
#[derive(Clone)]
pub struct ImageOut {
    /// Of the file, without an ending.
    pub name: String,
    recipe: Recipe,
}

/// The file of a picture that is being dragged. It is drawn while the mouse is still on its way out of the window.
pub struct DraggedImage {
    file: PathBuf,
    done: mpsc::Receiver<bool>,
}

impl DraggedImage {
    /// None when it couldn't be drawn. Waits for the last moment of it when the mouse was very quick.
    pub fn file(&self, until: Instant) -> Option<PathBuf> {
        let is_there = match self.done.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(worked) => worked,
            Err(_) => self.file.exists(),
        };
        is_there.then(|| self.file.clone())
    }
}

fn drawn(cache: &PictureCache, recipe: &Recipe, size: PixelSize) -> Result<Bitmap, String> {
    let made = cache.renderer.image(recipe, size, Quality::Full, &*cache.shelf, &Cancel::new());
    made.map_err(|error| error.to_string())
}

/// "Salt Marsh.png", "Salt Marsh 2.png"
fn unused(folder: &Path, name: &str, ending: &str) -> PathBuf {
    let first = folder.join(format!("{name}.{ending}"));
    if !first.exists() {
        return first;
    }
    (2..).map(|n| folder.join(format!("{name} {n}.{ending}"))).find(|file| !file.exists()).unwrap_or(first)
}

fn drag_folder() -> PathBuf {
    std::env::temp_dir().join("freshcoat-dragged")
}

fn sweep(folder: &Path) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let made = entry.metadata().and_then(|about| about.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
        if made.elapsed().is_ok_and(|age| age > DAY) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

impl WallpaperModel {
    /// None when it isn't in the library, or its photo is gone.
    pub fn image_out(&self, slot: &PictureSlot) -> Option<ImageOut> {
        let picture = self.picture(&slot.picture)?;
        if self.is_missing(&picture.recipe) {
            return None;
        }
        let light = slot.light.map_or_else(String::new, |light| format!(", {}", light.title().to_lowercase()));
        Some(ImageOut { name: file_name(&format!("{}{light}", picture.name)), recipe: self.recipe(slot)? })
    }

    fn images_of(&self, pictures: &[PictureID]) -> Vec<ImageOut> {
        pictures.iter().filter_map(|id| self.image_out(&PictureSlot::new(id.clone()))).collect()
    }

    /// As many pixels as the largest screen here has, and never fewer than a large screen would want.
    pub fn image_size(&self) -> PixelSize {
        let pixels = |size: PixelSize| u64::from(size.width) * u64::from(size.height);
        let largest = self.displays().iter().map(|display| display.size).max_by_key(|size| pixels(*size));
        let size = largest.unwrap_or_else(|| self.main_display().size);
        let much = (f64::from(LEAST) / f64::from(size.width.max(1))).max(1.0);
        PixelSize::new((f64::from(size.width) * much).round() as u32, (f64::from(size.height) * much).round() as u32)
    }

    /// Asks where, and saves pictures as images. Several go into one folder.
    pub fn save_images(&mut self, pictures: &[PictureID], cx: &mut Context<Self>) {
        self.save_these(self.images_of(pictures), cx);
    }

    /// One picture in one light.
    pub fn save_image(&mut self, slot: &PictureSlot, cx: &mut Context<Self>) {
        self.save_these(self.image_out(slot).into_iter().collect(), cx);
    }

    fn save_these(&mut self, images: Vec<ImageOut>, cx: &mut Context<Self>) {
        let Some(first) = images.first() else { return self.show_problem("Its photo is missing, so there is nothing to save.", cx) };
        // A lab never opens a panel.
        let is_lab = freshcoat_ui::lab::is_driven();
        let root = self.folder.root.clone();
        if images.len() == 1 {
            let name = first.name.clone();
            let asked = (!is_lab).then(|| save_panel(&name, &ENDINGS, "Save"));
            cx.spawn(async move |this, cx| {
                let file = match asked {
                    Some(asked) => asked.await,
                    None => Some(root.join(format!("{name}.png"))),
                };
                let Some((file, image)) = file.zip(images.into_iter().next()) else { return };
                if let Ok(saved) = this.update(cx, |model, cx| model.save_image_to(file, image, cx)) {
                    saved.await;
                }
            })
            .detach();
        } else {
            let asked = (!is_lab).then(|| OpenPanel { kind: OpenKind::Folder, prompt: "Save here", several: false }.open());
            cx.spawn(async move |this, cx| {
                let folder = match asked {
                    Some(asked) => asked.await.into_iter().next(),
                    None => Some(root.join("images")),
                };
                let Some(folder) = folder else { return };
                if let Ok(saved) = this.update(cx, |model, cx| model.save_images_to(folder, images, cx)) {
                    saved.await;
                }
            })
            .detach();
        }
    }

    /// Its ending says what kind of image. Whether it worked; a notice says so either way.
    pub fn save_image_to(&mut self, file: PathBuf, image: ImageOut, cx: &mut Context<Self>) -> Task<bool> {
        let (cache, size, to) = (self.cache().clone(), self.image_size(), file.clone());
        let saved = cx.background_executor().spawn(async move {
            let format = to.extension().and_then(|ending| ImageFormat::of(&ending.to_string_lossy())).unwrap_or(ImageFormat::Png);
            drawn(&cache, &image.recipe, size)?.write_as(format, &to, QUALITY).map_err(|error| error.to_string())
        });
        cx.spawn(async move |this, cx| {
            let saved = saved.await;
            let worked = saved.is_ok();
            this.update(cx, |model, cx| match saved {
                Ok(()) => {
                    let name = file.file_name().unwrap_or_default().to_string_lossy();
                    let text = format!("Saved {name}, {} × {}", size.width, size.height);
                    model.show_with(text, "Show in Finder", cx, move |_, _| reveal(std::slice::from_ref(&file)));
                }
                Err(problem) => model.show_problem(problem, cx),
            })
            .ok();
            worked
        })
    }

    /// One after the other into a folder, as PNGs. Nothing there is replaced. How many it were.
    pub fn save_images_to(&mut self, folder: PathBuf, images: Vec<ImageOut>, cx: &mut Context<Self>) -> Task<usize> {
        let (cache, size, all) = (self.cache().clone(), self.image_size(), images.len());
        let stop = Arc::new(AtomicBool::new(false));
        let (is_stopped, to, (tell, heard)) = (stop.clone(), folder.clone(), async_channel::unbounded());
        let saved = cx.background_executor().spawn(async move {
            let mut files = Vec::new();
            for (done, image) in images.into_iter().enumerate() {
                if is_stopped.load(Ordering::Relaxed) {
                    break;
                }
                let _ = tell.try_send(done);
                let file = unused(&to, &image.name, "png");
                let made = drawn(&cache, &image.recipe, size)
                    .and_then(|made| made.write_as(ImageFormat::Png, &file, QUALITY).map_err(|error| error.to_string()));
                match made {
                    Ok(()) => files.push(file),
                    Err(problem) => return (files, Some(problem)),
                }
            }
            (files, None)
        });
        let since = Instant::now();
        cx.spawn(async move |this, cx| {
            while let Ok(done) = heard.recv().await {
                if since.elapsed() >= QUIET {
                    this.update(cx, |model, cx| model.say_work(format!("Saving {} of {all}…", done + 1), &stop, cx)).ok();
                }
            }
            let (files, problem) = saved.await;
            let saved = files.len();
            this.update(cx, |model, cx| {
                model.end_work(&stop, cx);
                let place = folder.file_name().unwrap_or_default().to_string_lossy();
                let text = format!("Saved {} in {place}", count(saved, "image"));
                match problem {
                    Some(problem) if saved == 0 => model.show_problem(problem, cx),
                    Some(problem) => model.show_problem(format!("{text}, then: {problem}"), cx),
                    None if saved == 0 => {}
                    None => model.show_with(text, "Show in Finder", cx, move |_, _| reveal(&files)),
                }
            })
            .ok();
            saved
        })
    }

    /// For ⌘V in any other app. Whether it worked; a notice says so either way.
    pub fn copy_image(&mut self, slot: &PictureSlot, cx: &mut Context<Self>) -> Task<bool> {
        let Some(image) = self.image_out(slot) else {
            self.show_problem("Its photo is missing, so there is nothing to copy.", cx);
            return Task::ready(false);
        };
        let (cache, size) = (self.cache().clone(), self.image_size());
        let name = image.name.clone();
        let made = cx.background_executor().spawn(async move {
            drawn(&cache, &image.recipe, size)?.encoded_as(ImageFormat::Png, QUALITY).map_err(|error| error.to_string())
        });
        cx.spawn(async move |this, cx| {
            let made = made.await;
            let worked = made.is_ok();
            this.update(cx, |model, cx| match made {
                Ok(bytes) => {
                    // What somebody has copied is theirs: a test or a lab writes a file instead.
                    if RealMac::claim().is_some() {
                        cx.write_to_clipboard(ClipboardItem::new_image(&Image::from_bytes(gpui::ImageFormat::Png, bytes)));
                    } else {
                        fs::write(model.folder.root.join("copied.png"), bytes).ok();
                    }
                    model.show(format!("Copied {name} as an image"), cx);
                }
                Err(problem) => model.show_problem(problem, cx),
            })
            .ok();
            worked
        })
    }

    /// Words for ⌘V in any other app.
    pub fn copy_text(&self, text: String, cx: &mut Context<Self>) {
        if RealMac::claim().is_some() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        } else {
            fs::write(self.folder.root.join("copied.txt"), text).ok();
        }
    }

    /// Begins to draw what is being dragged, so its file is there when the mouse leaves the window.
    pub fn drag_image(&self, slot: &PictureSlot, cx: &Context<Self>) -> Option<DraggedImage> {
        static TURN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let image = self.image_out(slot)?;
        let own = format!("{}-{}", std::process::id(), TURN.fetch_add(1, Ordering::Relaxed));
        let file = drag_folder().join(own).join(format!("{}.png", image.name));
        let (cache, size, to) = (self.cache().clone(), self.image_size(), file.clone());
        let (tell, done) = mpsc::channel();
        cx.background_executor()
            .spawn(async move {
                sweep(&drag_folder());
                let made = drawn(&cache, &image.recipe, size)
                    .and_then(|made| made.write_as(ImageFormat::Png, &to, QUALITY).map_err(|error| error.to_string()));
                let _ = tell.send(made.is_ok());
            })
            .detach();
        Some(DraggedImage { file, done })
    }
}

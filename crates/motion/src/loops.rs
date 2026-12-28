use std::cell::Cell;
use std::collections::HashSet;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use freshcoat_kit::{Own, PixelSize, Recipe, WallpaperFolder};
use freshcoat_render::{Bitmap, Cancel, PhotoSource, PictureCache, RenderError, WallpaperRenderer};

use crate::av::{Quiet, Turn};
use crate::film::{self, FRAMES_PER_SECOND, FilmError, SECONDS, film_size};
use crate::moves;
use crate::pace::{Frames, Pace};

/// Of a whole loop.
pub(crate) const FRAMES: u32 = SECONDS as u32 * FRAMES_PER_SECOND;

/// The loops on disk: `live/loops/<name>.mov` in the library. All of them can be made again.
pub struct Loops {
    folder: PathBuf,
    renderer: Arc<WallpaperRenderer>,
    photos: Arc<dyn PhotoSource>,
    is_paused: AtomicBool,
}

impl Loops {
    /// Bump when the same recipe should move or be filmed differently, so its loop is made again.
    pub const VERSION: u32 = 2;
    /// Used so shortly ago, a loop doesn't need a new date. `WallpaperFolder::clear_loops` spares those of the last minute.
    const RECENT: Duration = Duration::from_secs(30);
    /// For drawing the pictures of one with a shape from a file. A stranger's can be as slow as it likes.
    const LONGEST: Duration = Duration::from_secs(20 * 60);

    pub fn new(folder: &WallpaperFolder, renderer: Arc<WallpaperRenderer>, photos: Arc<dyn PhotoSource>) -> Self {
        Self { folder: folder.root.join("live/loops"), renderer, photos, is_paused: AtomicBool::new(false) }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Where the loop of this name is or will be.
    pub fn file(&self, name: &str) -> PathBuf {
        self.folder.join(format!("{name}.mov"))
    }

    /// Names a loop by everything that changes it. Displays of one shape beyond 3840 pixels share theirs.
    pub fn name(recipe: &Recipe, size: PixelSize) -> String {
        format!("{}-{}", PictureCache::key(recipe, film_size(size)), Self::VERSION)
    }

    /// What a loop for something of this size takes in bytes. Few take more, most of them far less.
    pub fn guess(size: PixelSize) -> u64 {
        2 * film::plenty(film_size(size))
    }

    /// The loop, if it is made and can be read. Counts as using it.
    pub fn ready(&self, recipe: &Recipe, size: PixelSize) -> Option<PathBuf> {
        let file = self.file(&Self::name(recipe, size));
        let there = File::open(&file).ok()?;
        let about = there.metadata().ok().filter(|about| about.is_file())?;
        // Asked for every few seconds. A locked file keeps its date, which only makes it go earlier.
        if !about.modified().is_ok_and(|used| used.elapsed().is_ok_and(|ago| ago < Self::RECENT)) {
            let _ = there.set_modified(SystemTime::now());
        }
        Some(file)
    }

    /// Holds the film that is being made between two frames, and any later one, until it goes on. Cancelling works meanwhile, too.
    pub fn pause(&self, pauses: bool) {
        self.is_paused.store(pauses, Ordering::Release);
    }

    /// Makes the loop, or hands over the one that is there. Blocks for a minute or more, and waits while another one is made.
    /// Ask `moves` first: this films a picture that stands still, too.
    pub fn make(&self, recipe: &Recipe, size: PixelSize, cancel: &Cancel, progress: &dyn Fn(f32)) -> Result<PathBuf, FilmError> {
        let film = film_size(size);
        // With another file it would be another film from here on, and there is one for that already or will be.
        let files = || recipe.own().map(Own::stamp).collect::<Vec<_>>();
        let (began_with, all) = (files(), Cell::new(Duration::ZERO));
        let draw = |at, quality| {
            self.rest(cancel)?;
            let began = Instant::now();
            if all.get() > Self::LONGEST && !began_with.is_empty() {
                return Err(RenderError::Failed("Its shape takes the graphics chip too long for a film.".into()));
            }
            let frame = moves::frame(&self.renderer, recipe, at, film, quality, &*self.photos, cancel)?;
            all.set(all.get() + began.elapsed());
            if files() == began_with { Ok(frame) } else { Err(RenderError::Cancelled) }
        };
        self.make_with(recipe, size, cancel, progress, || {
            let mut frames = Frames::new(Pace::find(&draw)?, draw);
            Ok(move |index| frames.get(index))
        })
    }

    /// `open` is called when it is this film's turn and nothing else takes memory yet.
    fn make_with<F: FnMut(u32) -> Result<Bitmap, RenderError>>(
        &self,
        recipe: &Recipe,
        size: PixelSize,
        cancel: &Cancel,
        progress: &dyn Fn(f32),
        open: impl FnOnce() -> Result<F, RenderError>,
    ) -> Result<PathBuf, FilmError> {
        if let Some(there) = self.ready(recipe, size) {
            return Ok(there);
        }
        let turn = Turn::wait(cancel)?;
        // Made while this one waited.
        if let Some(there) = self.ready(recipe, size) {
            return Ok(there);
        }
        let _quiet = Quiet::new();
        let to = self.file(&Self::name(recipe, size));
        film::has_room(&self.folder)?;
        let mut frame = open()?;
        film::write_now(&turn, &to, film_size(size), FRAMES, cancel, progress, &mut frame)?;
        Ok(to)
    }

    fn rest(&self, cancel: &Cancel) -> Result<(), RenderError> {
        while self.is_paused.load(Ordering::Acquire) {
            if cancel.is_cancelled() {
                return Err(RenderError::Cancelled);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    }

    /// Removes loops that weren't used the longest until all of them fit into `limit` bytes. Those in `keeping` (names, with or
    /// without `.mov`) stay in any case. Also removes what a crash left behind.
    pub fn trim(&self, keeping: &HashSet<String>, limit: u64) {
        let Ok(files) = fs::read_dir(&self.folder) else { return };
        let long_ago = SystemTime::now() - Duration::from_secs(3600);
        let (mut total, mut rest) = (0, Vec::new());
        for file in files.flatten().map(|entry| entry.path()) {
            let Ok(about) = fs::metadata(&file) else { continue };
            let Ok(used) = about.modified() else { continue };
            let is_kept = |name: Option<&std::ffi::OsStr>| name.and_then(|name| name.to_str()).is_some_and(|name| keeping.contains(name));
            if file.extension().is_some_and(|kind| kind == "tmp") {
                // The date alone says little: films rest while the Mac sleeps.
                if used < long_ago && !film::is_being_written(&file) {
                    let _ = fs::remove_dir_all(&file);
                }
            } else if file.extension().is_none_or(|kind| kind != "mov") {
                continue;
            } else if is_kept(file.file_name()) || is_kept(file.file_stem()) {
                total += about.len();
            } else {
                rest.push((used, about.len(), file));
            }
        }
        rest.sort_by_key(|(used, ..)| std::cmp::Reverse(*used));
        for (_, size, file) in rest {
            total += size;
            if total > limit {
                let _ = fs::remove_file(&file);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use freshcoat_kit::Samples;
    use freshcoat_render::Quality;

    use super::*;

    struct NoPhotos;

    impl PhotoSource for NoPhotos {
        fn file(&self, _: &freshcoat_kit::PhotoBaseSource) -> Option<PathBuf> {
            None
        }
    }

    struct Shelf(Loops, PathBuf);

    impl Shelf {
        fn new(name: &str) -> Self {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/live").join(format!("{name}-{}", std::process::id()));
            let loops = Loops::new(&WallpaperFolder::new(&root), WallpaperRenderer::shared(), Arc::new(NoPhotos));
            fs::create_dir_all(&loops.folder).expect("a folder for the test");
            Self(loops, root)
        }

        fn put(&self, name: &str, bytes: usize, age: u64) {
            let file = self.0.folder.join(name);
            fs::write(&file, vec![0; bytes]).expect("a file");
            let used = SystemTime::now() - Duration::from_secs(age);
            File::options().append(true).open(&file).and_then(|file| file.set_modified(used)).expect("a date");
        }

        fn names(&self) -> Vec<String> {
            let files = fs::read_dir(&self.0.folder).expect("the folder");
            let mut names: Vec<_> = files.flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
            names.sort();
            names
        }
    }

    impl Drop for Shelf {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.1);
        }
    }

    #[test]
    fn the_ones_not_used_the_longest_go() {
        let shelf = Shelf::new("trim");
        shelf.put("old.mov", 40, 500);
        shelf.put("shown.mov", 40, 900);
        shelf.put("other.mov", 40, 800);
        shelf.put("middle.mov", 40, 300);
        shelf.put("new.mov", 40, 10);
        // Of this process, and longer ago than any film takes. No process has the number 100000.
        let asleep = format!(".asleep.mov.{}-0.tmp", std::process::id());
        for (draft, age) in [(".dead.mov.100000-0.tmp", 7200), (".new.mov.100000-0.tmp", 5), (&asleep, 7200)] {
            fs::create_dir(shelf.0.folder.join(draft)).expect("a draft");
            shelf.put(&format!("{draft}/film.mov"), 40, 5);
            let used = SystemTime::now() - Duration::from_secs(age);
            File::open(shelf.0.folder.join(draft)).and_then(|folder| folder.set_modified(used)).expect("a date");
        }
        let keeping = HashSet::from(["shown".to_owned(), "other.mov".to_owned()]);
        shelf.0.trim(&keeping, 165);
        assert_eq!(shelf.names(), [&*asleep, ".new.mov.100000-0.tmp", "middle.mov", "new.mov", "other.mov", "shown.mov"]);
        shelf.0.trim(&keeping, 10);
        assert_eq!(shelf.names(), [&*asleep, ".new.mov.100000-0.tmp", "other.mov", "shown.mov"]);
    }

    #[test]
    fn ready_is_what_can_be_read() {
        use std::os::unix::fs::PermissionsExt;
        let shelf = Shelf::new("ready");
        let (recipe, size) = (&Samples::pictures()[0].recipe, PixelSize::new(160, 100));
        let name = format!("{}.mov", Loops::name(recipe, size));
        let file = shelf.0.folder.join(&name);
        let ago = || fs::metadata(&file).and_then(|about| about.modified()).expect("a date").elapsed().expect("the past").as_secs();
        assert_eq!(shelf.0.ready(recipe, size), None);
        assert!(shelf.names().is_empty());
        // Only now and then a new date.
        shelf.put(&name, 40, 15);
        assert_eq!(shelf.0.ready(recipe, size), Some(file.clone()));
        assert!(ago() >= 15);
        // Also one that can't be written, as from a backup.
        shelf.put(&name, 40, 5000);
        fs::set_permissions(&file, fs::Permissions::from_mode(0o444)).expect("the test's own");
        assert_eq!(shelf.0.ready(recipe, size), Some(file.clone()));
        assert!(ago() < 15);
        fs::remove_file(&file).and_then(|()| fs::create_dir(&file)).expect("the test's own");
        assert_eq!(shelf.0.ready(recipe, size), None);
    }

    #[test]
    fn names_say_what_is_drawn() {
        let recipe = &Samples::pictures()[0].recipe;
        let size = PixelSize::new(3456, 2234);
        let name = Loops::name(recipe, size);
        assert_eq!(name, Loops::name(&recipe.clone(), size));
        assert_ne!(name, Loops::name(recipe, PixelSize::new(3456, 2160)));
        assert_ne!(name, Loops::name(&recipe.clone().with_seed(recipe.seed + 1.0), size));
        assert_eq!(Loops::name(recipe, PixelSize::new(5120, 2880)), Loops::name(recipe, PixelSize::new(3840, 2160)));
        assert!(name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    }

    #[test]
    fn made_once() {
        let shelf = Shelf::new("made");
        let recipe = &Samples::pictures()[0].recipe;
        let size = PixelSize::new(160, 100);
        assert_eq!(shelf.0.ready(recipe, size), None);
        let still = shelf.0.renderer.image(recipe, size, Quality::Full, &NoPhotos, &Cancel::new()).expect("a picture");
        let drawn = std::cell::Cell::new(0);
        let make = || {
            shelf.0.make_with(recipe, size, &Cancel::new(), &|_| {}, || {
                Ok(|index| {
                    assert!((0..480).contains(&index));
                    drawn.set(drawn.get() + 1);
                    Ok(still.clone())
                })
            })
        };
        let file = make().expect("a loop");
        assert_eq!(file, shelf.0.file(&Loops::name(recipe, size)));
        assert_eq!(make(), Ok(file.clone()));
        // The first few twice, to find out how much room the film needs.
        assert!((480..=500).contains(&drawn.get()), "{}", drawn.get());
        assert_eq!(shelf.0.ready(recipe, size), Some(file));
        assert_eq!(shelf.names().len(), 1);
    }

    #[test]
    fn a_stop_or_a_failure_leaves_nothing() {
        let shelf = Shelf::new("stopped");
        let recipe = &Samples::pictures()[0].recipe;
        let size = PixelSize::new(160, 100);
        let still = shelf.0.renderer.image(recipe, size, Quality::Full, &NoPhotos, &Cancel::new()).expect("a picture");
        let cancel = Cancel::new();
        let stopped = shelf.0.make_with(recipe, size, &cancel, &|_| {}, || {
            Ok(|index| {
                if index > 100 {
                    cancel.cancel();
                }
                Ok(still.clone())
            })
        });
        assert_eq!(stopped, Err(FilmError::Cancelled));
        let failed = shelf.0.make_with(recipe, size, &Cancel::new(), &|_| {}, || Ok(|_| Err(RenderError::NoGraphics)));
        assert_eq!(failed, Err(FilmError::Failed(RenderError::NoGraphics.to_string())));
        assert!(shelf.names().is_empty(), "{:?}", shelf.names());
        assert_eq!(shelf.0.ready(recipe, size), None);
    }

    #[test]
    fn a_pause_holds_it_and_a_stop_ends_it() {
        let shelf = Shelf::new("paused");
        let recipe = &Samples::pictures()[0].recipe;
        let size = PixelSize::new(320, 200);
        let (cancel, share) = (Cancel::new(), std::sync::Mutex::new(0.0_f32));
        let now = || *share.lock().expect("a share");
        let wait = |until: &dyn Fn() -> bool| {
            let began = Instant::now();
            while !until() {
                assert!(began.elapsed() < Duration::from_secs(60));
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        std::thread::scope(|scope| {
            let made = scope.spawn(|| shelf.0.make(recipe, size, &cancel, &|is| *share.lock().expect("a share") = is));
            wait(&|| now() > 0.0);
            shelf.0.pause(true);
            std::thread::sleep(Duration::from_millis(300));
            let held = now();
            std::thread::sleep(Duration::from_millis(300));
            assert_eq!(held, now());
            shelf.0.pause(false);
            wait(&|| now() > held);
            shelf.0.pause(true);
            cancel.cancel();
            let began = Instant::now();
            assert_eq!(made.join().expect("no panic"), Err(FilmError::Cancelled));
            assert!(began.elapsed() < Duration::from_secs(1), "{:?}", began.elapsed());
        });
        assert!(shelf.names().is_empty(), "{:?}", shelf.names());
    }
    /// Half of it would show the old shape, or none, under the name of a film that is fine.
    #[test]
    fn another_file_in_the_middle_ends_it() {
        use freshcoat_kit::{OwnFile, Palette, ShapeKind};
        let shelf = Shelf::new("changed");
        let put = |times: &str| {
            let text = format!(
                "// shape: Changing\nstatic float4 f(float2 u, constant P &q) {{ return float4(pal(q, fbm(u * {times} M(+ ring(q.phase, 0, .3)), 3)), 1); }}\n"
            );
            Own::put(OwnFile::read("changing", &text).expect("a shape"))
        };
        let recipe = Recipe::shaped(ShapeKind::Own(put("2.")), [], Palette::PLUM.colors);
        let is_changed = AtomicBool::new(false);
        let made = shelf.0.make(&recipe, PixelSize::new(160, 100), &Cancel::new(), &|is| {
            if is > 0.3 && !is_changed.swap(true, Ordering::Relaxed) {
                put("3.");
            }
        });
        assert_eq!((made, is_changed.into_inner()), (Err(FilmError::Cancelled), true));
        assert!(shelf.names().is_empty(), "{:?}", shelf.names());
    }
}

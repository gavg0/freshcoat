//! Your own videos: what is there at once, what comes later and what is said meanwhile.

use std::{
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    },
    thread::sleep,
    time::Duration,
};

use freshcoat_kit::{Mode, PhotoBaseSource, Picture, PixelSize, Recipe, WallpaperFolder, new_id};
use freshcoat_model::{FilmMaker, Movement, PhotoInHand};
use freshcoat_motion::FilmError;
use freshcoat_render::{Bitmap, Cancel, PhotoFile};
use gpui::AsyncApp;

use crate::{desk::*, film::film, tests};

tests![
    a_video_is_a_photo_at_once_and_moves_later,
    several_videos_have_one_notice,
    the_progress_makes_room_for_other_news,
    stopped_it_stays_a_photo_until_it_comes_again,
    the_same_video_twice_is_one_picture,
    two_videos_that_begin_black_are_two_pictures,
    a_video_and_its_first_frame_as_a_photo,
    what_a_file_is_counts_and_not_its_name,
    files_that_are_no_video_say_what_they_are,
    a_video_goes_into_a_collection,
    with_a_print_effect_on_it_it_stands_still,
    macos_makes_the_loop,
];

/// One colour.
fn plain(width: u32, height: u32, color: [u8; 3]) -> Bitmap {
    let file = std::env::temp_dir().join(format!("freshcoat-{}.png", new_id()));
    image::RgbImage::from_pixel(width, height, image::Rgb(color)).save(&file).unwrap();
    let bitmap = PhotoFile::load(&file, 0, 4096).unwrap();
    fs::remove_file(file).unwrap();
    bitmap
}

/// Makes loops as fast as told to, and fails when told to.
#[derive(Default)]
pub struct Maker {
    pub is_held: AtomicBool,
    pub fails: Mutex<VecDeque<FilmError>>,
    pub begun: AtomicUsize,
    /// The one with this number, counted from 1, gets to 10 % and stays there.
    pub stuck: AtomicUsize,
    /// What was in the videos.
    pub made: Mutex<Vec<String>>,
}

impl FilmMaker for Maker {
    fn first_frame(&self, video: &Path) -> Result<Bitmap, FilmError> {
        let words = String::from_utf8_lossy(&fs::read(video).unwrap()).into_owned();
        if words.contains("slow") {
            sleep(Duration::from_millis(50));
        }
        match words.split(' ').next_back() {
            Some("broken") => Err(FilmError::Unreadable),
            Some("short") => Err(FilmError::TooShort),
            _ => {
                let shade = if words.contains("black") { 0 } else { words.bytes().fold(7_u8, |sum, byte| sum.wrapping_mul(31) ^ byte) };
                Ok(plain(64, 40, [90, shade / 2, shade]))
            }
        }
    }

    fn loop_from(&self, video: &Path, to: &Path, cancel: &Cancel, progress: &dyn Fn(f32)) -> Result<(), FilmError> {
        let number = self.begun.fetch_add(1, SeqCst) + 1;
        let is_stuck = || self.stuck.load(SeqCst) == number;
        progress(if is_stuck() { 0.1 } else { 0.4 });
        while (self.is_held.load(SeqCst) || is_stuck()) && !cancel.is_cancelled() {
            sleep(Duration::from_millis(1));
        }
        if cancel.is_cancelled() {
            return Err(FilmError::Cancelled);
        }
        if let Some(error) = self.fails.lock().unwrap().pop_front() {
            return Err(error);
        }
        let words = fs::read_to_string(video).map_err(|_| FilmError::Unreadable)?;
        fs::write(to, film(words.as_bytes())).unwrap();
        self.made.lock().unwrap().push(words);
        Ok(())
    }
}

pub struct Bag {
    pub desk: Desk,
    pub maker: Arc<Maker>,
    camera: PathBuf,
}

impl Bag {
    pub fn new(cx: AsyncApp) -> Self {
        Self::at(None, now(), cx)
    }

    /// With this library, as after a restart.
    pub fn at(folder: Option<WallpaperFolder>, at: freshcoat_kit::Date, cx: AsyncApp) -> Self {
        let maker = Arc::new(Maker::default());
        let desk = Desk::making(Some(maker.clone()), at, vec![laptop()], false, folder, cx);
        let camera = desk.folder.root.join("camera");
        fs::create_dir_all(&camera).unwrap();
        Self { desk, maker, camera }
    }

    pub fn video(&self, name: &str, words: &str) -> PathBuf {
        let file = self.camera.join(name);
        fs::write(&file, format!("\0\0\0\x14ftypqt  {words}")).unwrap();
        file
    }

    pub async fn take(&self, file: &Path) -> PhotoInHand {
        self.desk.go(|model, cx| model.take_in(vec![file.to_owned()], None, cx)).await.expect("a photo")
    }

    /// Brought in and kept as it is.
    pub async fn keep(&self, file: &Path) -> Picture {
        let photo = self.take(file).await;
        self.desk.go(|model, cx| model.keep_photo(&photo, cx))
    }

    pub async fn keep_all(&self, files: &[PathBuf]) {
        self.desk.go(|model, cx| model.take_in(files.to_vec(), Some(GLASS), cx)).await;
    }

    pub fn waiting(&self) -> usize {
        self.desk.folder.all_incoming().len()
    }

    pub fn moves(&self, recipe: &Recipe) -> bool {
        self.desk.read(|model| matches!(model.movement(recipe), Movement::Video(file) if file.is_file()))
    }

    pub async fn until_said(&self, text: &str) {
        for _ in 0..4000 {
            if self.desk.notice().is_some_and(|notice| notice == text) {
                return;
            }
            self.desk.wait(5).await;
        }
        panic!("never said {text:?}, but {:?}", self.desk.notice());
    }

    pub fn hold(&self, is_held: bool) {
        self.maker.is_held.store(is_held, SeqCst);
    }

    pub async fn until_begun(&self, count: usize) {
        self.desk.until(|_| self.maker.begun.load(SeqCst) == count).await;
    }

    /// Nothing is left over in the folder where videos wait, not even a draft.
    pub fn assert_empty(&self) {
        let left: Vec<_> = fs::read_dir(self.desk.folder.incoming()).into_iter().flatten().flatten().map(|file| file.path()).collect();
        assert!(left.is_empty(), "{left:?}");
    }
}

pub fn photo_of(picture: &Picture) -> PhotoBaseSource {
    picture.recipe.photo().expect("a photo").source.clone()
}

async fn a_video_is_a_photo_at_once_and_moves_later(cx: AsyncApp) {
    let bag = Bag::new(cx);
    bag.hold(true);
    let beach = bag.keep(&bag.video("Beach_walk.mov", "sand")).await;
    assert_eq!(beach.name, "Beach walk");
    assert!(bag.desk.folder.photo_file(&name_of(&beach)).is_some());
    assert_eq!(bag.desk.read(|model| (model.movement(&beach.recipe), model.video_seconds(&beach.recipe))), (Movement::Still, None));
    assert_eq!(bag.waiting(), 1);
    bag.until_said("Preparing Beach walk, 40 %").await;
    let notice = bag.desk.read(|model| model.notice().cloned()).unwrap();
    assert_eq!((notice.action.as_deref(), notice.is_problem), (Some("Stop"), false));
    let changes = bag.desk.driver.changes.get();
    bag.hold(false);
    bag.until_said("Beach walk moves now").await;
    assert!(bag.moves(&beach.recipe) && bag.desk.driver.changes.get() > changes);
    assert_eq!(bag.desk.read(|model| model.video_seconds(&beach.recipe)), Some(8.0));
    bag.assert_empty();
}

fn name_of(picture: &Picture) -> String {
    let PhotoBaseSource::File(name) = photo_of(picture) else { panic!() };
    name
}

async fn several_videos_have_one_notice(cx: AsyncApp) {
    let bag = Bag::new(cx);
    bag.hold(true);
    let files = [("a.mov", "one"), ("b.mp4", "two"), ("c.M4V", "three")].map(|(name, words)| bag.video(name, words));
    bag.keep_all(&[&files[..], &[bag.desk.photo("still.png")]].concat()).await;
    assert_eq!(bag.desk.notice().as_deref(), Some("Added 1 photo and 3 videos to Glass Works"));
    bag.desk.go(|model, cx| model.dismiss_notice(cx));
    bag.until_said("Preparing 3 videos, 13 %").await;
    let id = bag.desk.read(|model| model.notice().map(|notice| notice.id));
    bag.maker.made.lock().unwrap().clear();
    bag.hold(false);
    let mut ids = Vec::new();
    bag.desk
        .until(|model| {
            let notice = model.notice().unwrap();
            let is_through = notice.text == "3 videos move now";
            if !is_through {
                ids.push(Some(notice.id));
            }
            is_through
        })
        .await;
    assert!(ids.iter().all(|other| *other == id), "one bar from the first to the last");
    assert_eq!(
        bag.maker.made.lock().unwrap().iter().map(|words| words.split(' ').next_back().unwrap().to_owned()).collect::<Vec<_>>(),
        ["one", "two", "three"]
    );
    bag.assert_empty();
}

async fn the_progress_makes_room_for_other_news(cx: AsyncApp) {
    let bag = Bag::new(cx);
    bag.hold(true);
    bag.keep(&bag.video("Rain.mov", "drops")).await;
    bag.until_said("Preparing Rain, 40 %").await;
    bag.desk.delete(BLUE);
    assert_eq!(bag.desk.notice().as_deref(), Some("Deleted Blue Sheets"));
    // It gets ready while Undo is up. That stays, and its news come after it.
    bag.hold(false);
    bag.desk.until(|model| model.pictures().values().any(|own| model.video_seconds(&own.recipe).is_some())).await;
    assert_eq!(bag.desk.notice().as_deref(), Some("Deleted Blue Sheets"));
    bag.desk.undo();
    assert!(bag.desk.read(|model| model.picture(BLUE).is_some()));
    assert_eq!(bag.desk.notice().as_deref(), Some("Rain moves now"));

    bag.hold(true);
    bag.keep(&bag.video("Snow.mov", "flakes")).await;
    bag.until_said("Preparing Snow, 40 %").await;
    bag.desk.go(|model, cx| model.show("Something else", cx));
    assert_eq!(bag.desk.notice().as_deref(), Some("Something else"));
    bag.desk.go(|model, cx| model.dismiss_notice(cx));
    assert_eq!(bag.desk.notice().as_deref(), Some("Preparing Snow, 40 %"));
    bag.hold(false);
}

async fn stopped_it_stays_a_photo_until_it_comes_again(cx: AsyncApp) {
    let bag = Bag::new(cx);
    let file = bag.video("Rain.mov", "drops");
    bag.hold(true);
    let rain = bag.keep(&file).await;
    bag.until_said("Preparing Rain, 40 %").await;
    bag.desk.undo();
    assert_eq!(bag.desk.notice().as_deref(), Some("Rain stays a photo"));
    assert!(bag.desk.read(|model| model.picture(&rain.id).is_some()) && bag.waiting() == 0);
    bag.hold(false);
    bag.desk.wait(50).await;
    assert!(!bag.moves(&rain.recipe) && bag.maker.made.lock().unwrap().is_empty());
    bag.assert_empty();
    assert_eq!(bag.keep(&file).await.id, rain.id);
    bag.desk.until(|model| model.video_seconds(&rain.recipe).is_some()).await;
}

async fn the_same_video_twice_is_one_picture(cx: AsyncApp) {
    let bag = Bag::new(cx);
    let count = bag.desk.read(|model| model.pictures().len());
    let (file, other) = (bag.video("Rain.mov", "drops"), bag.video("Copy of rain.mov", "drops"));
    bag.hold(true);
    let rain = bag.keep(&file).await;
    bag.until_begun(1).await;
    // Twice at once, while it is being prepared.
    bag.keep_all(&[file.clone(), other.clone()]).await;
    assert_eq!((bag.waiting(), bag.desk.read(|model| model.pictures().len())), (1, count + 1));
    bag.hold(false);
    bag.desk.until(|model| model.video_seconds(&rain.recipe).is_some()).await;
    // And once more when it is there.
    assert_eq!(bag.keep(&other).await.id, rain.id);
    bag.desk.wait(30).await;
    assert_eq!(bag.maker.begun.load(SeqCst), 1);
    assert!(bag.moves(&rain.recipe));
    bag.assert_empty();
}

async fn two_videos_that_begin_black_are_two_pictures(cx: AsyncApp) {
    let bag = Bag::new(cx);
    let one = bag.keep(&bag.video("One.mov", "black then a beach")).await;
    let two = bag.keep(&bag.video("Two.mov", "black then a forest")).await;
    assert_ne!(photo_of(&one), photo_of(&two));
    bag.desk.until(|model| [&one, &two].iter().all(|own| model.video_seconds(&own.recipe).is_some())).await;
    let inside = |own: &Picture| fs::read(bag.desk.folder.video_of(&photo_of(own)).unwrap()).unwrap();
    assert!(String::from_utf8_lossy(&inside(&one)).contains("beach") && String::from_utf8_lossy(&inside(&two)).contains("forest"));
}

async fn a_video_and_its_first_frame_as_a_photo(cx: AsyncApp) {
    let bag = Bag::new(cx);
    let video = bag.video("Rain.mov", "drops");
    let frame = bag.desk.folder.root.join("camera/Frame.heic");
    fs::write(&frame, bag.maker.first_frame(&video).unwrap().encoded(0.92).unwrap()).unwrap();
    let still = bag.keep(&frame).await;
    let rain = bag.keep(&video).await;
    assert_ne!(still.id, rain.id);
    bag.desk.until(|model| model.video_seconds(&rain.recipe).is_some()).await;
    assert!(!bag.moves(&still.recipe));
    bag.desk.go(|model, cx| {
        // Its wall is closed.
        model.photo_in_hand = None;
        model.take_out_again(std::slice::from_ref(&rain.id), &[], &[], cx);
    });
    assert!(!bag.moves(&rain.recipe) && bag.desk.folder.photo_file(&name_of(&still)).is_some());
    assert!(bag.desk.read(|model| model.picture(&still.id).is_some()));
}

async fn what_a_file_is_counts_and_not_its_name(cx: AsyncApp) {
    let bag = Bag::new(cx);
    let photo = bag.desk.photo("beach.png");
    let named_wrong = photo.with_file_name("beach.mov");
    fs::rename(photo, &named_wrong).unwrap();
    let beach = bag.keep(&named_wrong).await;
    assert!(name_of(&beach).ends_with(".png") && bag.waiting() == 0);
    let rain = bag.keep(&bag.video("Rain", "drops")).await;
    let snow = bag.keep(&bag.video("Snow.jpg", "flakes")).await;
    bag.desk.until(|model| [&rain, &snow].iter().all(|own| model.video_seconds(&own.recipe).is_some())).await;
}

async fn files_that_are_no_video_say_what_they_are(cx: AsyncApp) {
    let bag = Bag::new(cx);
    let said = async |files: Vec<PathBuf>| {
        let taken = bag.desk.go(|model, cx| model.take_in(files, None, cx)).await;
        assert!(taken.is_none());
        let notice = bag.desk.read(|model| model.notice().cloned()).unwrap();
        assert!(notice.is_problem);
        notice.text.to_string()
    };
    let (broken, short) = (bag.video("holiday.mov", "is broken"), bag.video("blink.mp4", "is short"));
    let words = broken.with_file_name("words.txt");
    fs::write(&words, "words").unwrap();
    fs::create_dir(broken.with_file_name("folder.mov")).unwrap();
    assert_eq!(said(vec![broken.clone()]).await, "holiday.mov isn't a video macOS can play.");
    assert_eq!(said(vec![short.clone()]).await, "blink.mp4 is shorter than half a second, so there is nothing to loop.");
    assert_eq!(said(vec![broken.with_file_name("folder.mov")]).await, "There is no photo or video in folder.mov.");
    assert_eq!(said(vec![broken.with_file_name("gone.mov")]).await, "gone.mov isn't a photo or video Freshcoat can read.");
    assert_eq!(said(vec![broken.clone(), words.clone()]).await, "holiday.mov and words.txt aren't photos or videos Freshcoat can read.");
    let both = "blink.mp4 is shorter than half a second, so there is nothing to loop. \
                words.txt and holiday.mov aren't photos or videos Freshcoat can read.";
    assert_eq!(said(vec![words, broken, short]).await, both);
    bag.assert_empty();
}

async fn a_video_goes_into_a_collection(cx: AsyncApp) {
    let bag = Bag::new(cx);
    let file = bag.video("Rain.mov", "drops");
    bag.desk.go(|model, cx| {
        model.bring_photos(vec![file], GLASS, cx, |model, ids, cx| model.place_picture(&ids[0], GLASS, 0, cx));
    });
    bag.desk.until(|model| model.notice().is_some()).await;
    assert_eq!(bag.desk.notice().as_deref(), Some("Added Rain"));
    let id = bag.desk.collection(GLASS).pictures[0].clone();
    bag.desk.until(|model| model.picture(&id).is_some_and(|rain| model.video_seconds(&rain.recipe).is_some())).await;
}

async fn with_a_print_effect_on_it_it_stands_still(cx: AsyncApp) {
    let bag = Bag::new(cx);
    let rain = bag.keep(&bag.video("Rain.mov", "drops")).await;
    bag.desk.until(|model| model.video_seconds(&rain.recipe).is_some()).await;
    let printed = Recipe { grain: 0.4, ..rain.recipe.clone() };
    assert_eq!(bag.desk.read(|model| model.movement(&printed)), Movement::Still);
    let mine = bag.desk.go(|model, cx| model.new_collection("Mine", vec![rain.id.clone()], Mode::Single, cx));
    assert_eq!(mine.pictures, [rain.id]);
}

/// The real thing once: a film of a second comes in, a loop goes out, and its header says what the pages show.
async fn macos_makes_the_loop(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let file = desk.folder.root.join("camera/Dunes.mov");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let to = file.clone();
    let shot = desk.cx.background_executor().spawn(async move {
        let frame = |index: u32| Ok(plain(192, 128, [160, 90, 40 + index as u8 * 4]));
        freshcoat_motion::write(&to, PixelSize::new(192, 128), 36, &Cancel::new(), &|_| {}, &mut { frame })
    });
    if shot.await == Err(FilmError::DiskFull) {
        return println!("no room to try this");
    }
    let dunes = desk.go(|model, cx| model.take_in(vec![file.clone()], None, cx)).await.unwrap();
    let again = desk.go(|model, cx| model.take_in(vec![file.clone()], None, cx)).await.unwrap();
    assert_eq!(dunes, again, "the same photo each time");
    fs::remove_file(file).unwrap();
    let dunes = desk.go(|model, cx| model.keep_photo(&dunes, cx));
    desk.until(|model| model.movement(&dunes.recipe).moves()).await;
    let seconds = desk.read(|model| model.video_seconds(&dunes.recipe)).unwrap();
    assert!((8.0..9.5).contains(&seconds), "{seconds}");
    assert!(desk.folder.all_incoming().is_empty());
}

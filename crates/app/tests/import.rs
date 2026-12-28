//! Files from outside coming into a library in a temporary folder.
//!
//! gpui's entities need an app, and an app needs the main thread, so this runs its tests itself, one after the other.

use std::{
    cell::Cell,
    fs,
    future::Future,
    os::unix::fs::PermissionsExt,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    pin::Pin,
    rc::Rc,
    task::Poll,
    time::Duration,
};

use film::film;
use freshcoat::import::{
    ImportSheet, SheetDid,
    files::{add_all, look_into},
};
use freshcoat_kit::{Base, Bundle, Own, PhotoBase, Recipe, Samples, ShapeKind, WallpaperCollection, WallpaperFolder, new_id};
use freshcoat_model::{WallpaperModel, fixtures::Fixture};
use gpui::{AppContext, AsyncApp, Entity};

#[path = "../../kit/tests/kit/film.rs"]
mod film;

type Test = (&'static str, fn(AsyncApp) -> Pin<Box<dyn Future<Output = ()>>>);

const TESTS: &[Test] = &[
    ("several_files_are_one_notice_and_one_undo", |cx| Box::pin(several_files_are_one_notice_and_one_undo(cx))),
    ("one_file_is_named", |cx| Box::pin(one_file_is_named(cx))),
    ("what_is_here_already_is_no_news", |cx| Box::pin(what_is_here_already_is_no_news(cx))),
    ("files_that_come_later_are_asked_about_too", |cx| Box::pin(files_that_come_later_are_asked_about_too(cx))),
    ("adding_goes_on_without_the_sheet", |cx| Box::pin(adding_goes_on_without_the_sheet(cx))),
    ("half_of_several_files_can_be_undone", |cx| Box::pin(half_of_several_files_can_be_undone(cx))),
    ("several_that_couldnt_be_taken_out_stay_whole", |cx| Box::pin(several_that_couldnt_be_taken_out_stay_whole(cx))),
    ("several_that_got_stuck_say_so_without_another_undo", |cx| Box::pin(several_that_got_stuck_say_so_without_another_undo(cx))),
    ("what_was_here_before_the_files_stays", |cx| Box::pin(what_was_here_before_the_files_stays(cx))),
    ("a_video_a_known_picture_misses_is_news", |cx| Box::pin(a_video_a_known_picture_misses_is_news(cx))),
    ("videos_of_files_that_failed_can_be_undone", |cx| Box::pin(videos_of_files_that_failed_can_be_undone(cx))),
    ("a_shape_that_came_along_is_asked_about_next", |cx| Box::pin(a_shape_that_came_along_is_asked_about_next(cx))),
];

/// Until it is dropped, nothing can be written there.
struct Full(PathBuf);

impl Full {
    fn new(folder: PathBuf) -> Self {
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
        Self(folder)
    }
}

impl Drop for Full {
    fn drop(&mut self) {
        fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755)).ok();
    }
}

struct Desk {
    model: Entity<WallpaperModel>,
    folder: PathBuf,
    cx: AsyncApp,
}

impl Desk {
    fn new(cx: AsyncApp) -> Self {
        let fixture = Fixture { place: None, has_mac_wallpapers: false, ..Fixture::default() };
        let model = cx.update(|cx| fixture.model(cx));
        let folder = support().join(new_id());
        std::fs::create_dir_all(&folder).expect("a folder");
        Self { model, folder, cx }
    }

    fn read<T>(&self, f: impl FnOnce(&WallpaperModel) -> T) -> T {
        self.cx.clone().update_entity(&self.model, |model, _| f(model))
    }

    /// How many collections and pictures there are.
    fn count(&self) -> (usize, usize) {
        self.read(|model| (model.collections().len(), model.pictures().len()))
    }

    fn notice(&self) -> Option<String> {
        self.read(|model| model.notice().map(|notice| notice.text.to_string()))
    }

    fn undo(&self) {
        self.cx.clone().update_entity(&self.model, WallpaperModel::perform_notice);
    }

    fn library(&self) -> WallpaperFolder {
        self.read(|model| model.folder.clone())
    }

    fn assert_problem(&self) {
        let notice = self.read(|model| model.notice().cloned()).expect("something is said");
        assert!(notice.is_problem && notice.action.is_none() && notice.text.contains("couldn't be saved"), "{}", notice.text);
    }

    /// One collection of new pictures.
    fn file(&self, name: &str, pictures: usize) -> PathBuf {
        let mut bundle = Bundle::default();
        for (i, starter) in Samples::pictures().iter().take(pictures).enumerate() {
            let recipe = Recipe { seed: starter.recipe.seed + 7.0, ..starter.recipe.clone() };
            bundle.pictures.push(freshcoat_kit::Picture { id: new_id(), name: format!("{name} {i}"), recipe, ..starter.clone() });
        }
        let ids: Vec<_> = bundle.pictures.iter().map(|picture| picture.id.clone()).collect();
        bundle.collections.push(WallpaperCollection::new(name, ids));
        let file = self.folder.join(format!("{name}.freshcoat"));
        bundle.write(&file).expect("a file");
        file
    }

    fn sheet(&self, files: Vec<PathBuf>) -> Entity<ImportSheet> {
        self.cx.clone().new(|cx| {
            let mut sheet = ImportSheet::new(self.model.clone(), cx);
            sheet.more(files, cx);
            sheet
        })
    }

    async fn until(&self, what: &str, mut is_so: impl FnMut() -> bool) {
        for _ in 0..1200 {
            if is_so() {
                return;
            }
            self.cx.background_executor().timer(Duration::from_millis(5)).await;
        }
        panic!("it never happened: {what}");
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.folder).ok();
    }
}

async fn several_files_are_one_notice_and_one_undo(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let before = desk.count();
    let files = vec![desk.file("Tides", 3), desk.folder.join("gone.freshcoat"), desk.file("Embers", 4)];
    let new = add_all(files, &desk.model, &mut desk.cx.clone()).await;
    assert_eq!((new.collections.len(), new.pictures.len()), (2, 7));
    assert_eq!(desk.count(), (before.0 + 2, before.1 + 7));
    assert_eq!(desk.notice().as_deref(), Some("Added 2 collections and 7 pictures. 1 file couldn't be added"));
    desk.cx.clone().update_entity(&desk.model, WallpaperModel::perform_notice);
    assert_eq!(desk.count(), before);
    assert_eq!(desk.notice().as_deref(), Some("Took it out again"));
}

async fn one_file_is_named(cx: AsyncApp) {
    let desk = Desk::new(cx);
    add_all(vec![desk.file("Tides", 3)], &desk.model, &mut desk.cx.clone()).await;
    assert_eq!(desk.notice().as_deref(), Some("Added Tides with 3 pictures"));
}

async fn what_is_here_already_is_no_news(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let (tides, embers) = (desk.file("Tides", 3), desk.file("Embers", 2));
    let library = desk.read(|model| model.folder.clone());
    let is_news = |file: &Path| look_into(vec![file.to_owned()], &library)[0].news().is_some();
    assert!(is_news(&tides));
    add_all(vec![tides.clone()], &desk.model, &mut desk.cx.clone()).await;
    assert!(!is_news(&tides) && is_news(&embers));
    // Changed here since: the file has the old one.
    let (id, name) =
        desk.read(|model| model.pictures().values().find(|own| own.name == "Tides 1").map(|own| (own.id.clone(), "Low tide"))).unwrap();
    desk.cx.clone().update_entity(&desk.model, |model, cx| model.rename_picture(&id, name, cx));
    assert!(is_news(&tides));
}

/// Two files with a picture each that is here already, but stood still until now.
async fn a_video_a_known_picture_misses_is_news(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let library = desk.library();
    let mut files = Vec::new();
    for name in ["Rain", "Snow"] {
        let photo = library.store_photo(format!("\0\0\0\x18ftypheic {name}").as_bytes(), "heic").unwrap();
        fs::write(library.video_place(&photo).unwrap(), film(name.as_bytes())).unwrap();
        let picture = freshcoat_kit::Picture::new(name, Recipe::plain(PhotoBase::new(photo)));
        library.save_picture(&picture).unwrap();
        files.push(desk.folder.join(format!("{name}.freshcoat")));
        Bundle::gather(&library, &[picture.id], &[]).write(&files[files.len() - 1]).unwrap();
    }
    let videos = || fs::read_dir(library.photos()).unwrap().flatten().filter(|file| file.path().extension().unwrap() == "mov").count();
    desk.cx.clone().update_entity(&desk.model, |model, cx| model.refresh(cx));
    let look = || look_into(files.clone(), &library);
    assert!(look().iter().all(|file| file.news().is_none() && file.inside.as_ref().unwrap().count() == "1 picture from a video"));
    for file in fs::read_dir(library.photos()).unwrap().flatten().map(|file| file.path()) {
        if file.extension().unwrap() == "mov" {
            fs::remove_file(file).unwrap();
        }
    }
    assert!(look().iter().all(|file| file.news().is_some()));
    let count = desk.count();
    add_all(files.clone(), &desk.model, &mut desk.cx.clone()).await;
    assert_eq!((desk.notice().as_deref(), videos(), desk.count()), (Some("Added 2 videos"), 2, count));
    desk.undo();
    assert_eq!((videos(), desk.count()), (0, count));
}

/// The pictures are here and get their videos, the collections can't be saved.
async fn videos_of_files_that_failed_can_be_undone(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let (library, mut files, mut videos) = (desk.library(), Vec::new(), Vec::new());
    for name in ["Hail", "Fog"] {
        let photo = library.store_photo(format!("\0\0\0\x18ftypheic {name}").as_bytes(), "heic").unwrap();
        videos.push(library.video_place(&photo).unwrap());
        fs::write(&videos[videos.len() - 1], film(name.as_bytes())).unwrap();
        let picture = freshcoat_kit::Picture::new(name, Recipe::plain(PhotoBase::new(photo)));
        library.save_picture(&picture).unwrap();
        let shelf = WallpaperCollection::new(name, [picture.id]);
        library.save_collection(&shelf).unwrap();
        files.push(desk.folder.join(format!("{name}.freshcoat")));
        Bundle::gather(&library, &[], std::slice::from_ref(&shelf.id)).write(&files[files.len() - 1]).unwrap();
        fs::remove_file(library.collection_file(&shelf.id)).unwrap();
    }
    videos.iter().for_each(|video| fs::remove_file(video).unwrap());
    desk.cx.clone().update_entity(&desk.model, |model, cx| model.refresh(cx));
    let count = desk.count();
    let full = Full::new(library.collections());
    add_all(files, &desk.model, &mut desk.cx.clone()).await;
    assert_eq!(desk.notice().as_deref(), Some("Added 2 videos. 2 files couldn't be added in full"));
    assert!(videos.iter().all(|video| video.is_file()));
    drop(full);
    desk.undo();
    assert!(videos.iter().all(|video| !video.exists()) && desk.count() == count);
}

async fn files_that_come_later_are_asked_about_too(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let before = desk.count();
    let (tides, embers, moss) = (desk.file("Tides", 3), desk.file("Embers", 4), desk.file("Moss", 2));
    let sheet = desk.sheet(vec![tides.clone()]);
    let (closed, heard) = (Rc::new(Cell::new(false)), sheet.clone());
    let tell = closed.clone();
    desk.cx.update(|cx| cx.subscribe(&heard, move |_, did, _| tell.set(tell.get() || matches!(did, SheetDid::Closed))).detach());
    let mut cx = desk.cx.clone();
    let names = |cx: &mut AsyncApp| sheet.update(cx, |sheet, _| sheet.files().iter().map(|file| file.name.clone()).collect::<Vec<_>>());

    desk.until("the first is read", || names(&mut desk.cx.clone()) == ["Tides"]).await;
    // Opened again, and another one with it.
    sheet.update(&mut cx, |sheet, cx| sheet.more(vec![tides, embers], cx));
    desk.until("the second joins it", || names(&mut desk.cx.clone()) == ["Tides", "Embers"]).await;
    sheet.update(&mut cx, |sheet, cx| {
        sheet.add(cx);
        sheet.more(vec![moss], cx);
    });
    desk.until("the third is asked about", || names(&mut desk.cx.clone()) == ["Moss"]).await;
    assert_eq!(desk.count(), (before.0 + 2, before.1 + 7));
    assert!(sheet.update(&mut cx, |sheet, _| sheet.is_asking()) && !closed.get());
    sheet.update(&mut cx, ImportSheet::add);
    desk.until("it closes", || closed.get()).await;
    assert_eq!(desk.count(), (before.0 + 3, before.1 + 9));
}

async fn adding_goes_on_without_the_sheet(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let before = desk.count();
    let sheet = desk.sheet(vec![desk.file("Tides", 3), desk.file("Embers", 4)]);
    let mut cx = desk.cx.clone();
    desk.until("both are read", || sheet.update(&mut desk.cx.clone(), |sheet, _| sheet.files().len()) == 2).await;
    sheet.update(&mut cx, ImportSheet::add);
    drop(sheet);
    desk.until("both are there", || desk.count() == (before.0 + 2, before.1 + 7)).await;
}

async fn half_of_several_files_can_be_undone(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let before = desk.count();
    let files = vec![desk.file("Tides", 3), desk.file("Embers", 4)];
    let full = Full::new(desk.library().collections());
    add_all(files, &desk.model, &mut desk.cx.clone()).await;
    assert_eq!(desk.notice().as_deref(), Some("Added 7 pictures. 2 files couldn't be added in full"));
    drop(full);
    desk.undo();
    assert_eq!((desk.count(), desk.notice().as_deref()), (before, Some("Took it out again")));
}

async fn several_that_couldnt_be_taken_out_stay_whole(cx: AsyncApp) {
    for is_pictures in [true, false] {
        let desk = Desk::new(cx.clone());
        let files = vec![desk.file("Tides", 3), desk.file("Embers", 4)];
        add_all(files, &desk.model, &mut desk.cx.clone()).await;
        let (there, library) = (desk.count(), desk.library());
        let _full = Full::new(if is_pictures { library.pictures() } else { library.collections() });
        desk.undo();
        desk.assert_problem();
        assert_eq!(desk.count(), if is_pictures { (there.0 - 2, there.1) } else { there });
    }
}

/// An Undo of the Undo would bring back the pictures and not their collections.
async fn several_that_got_stuck_say_so_without_another_undo(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let before = desk.count();
    let files = vec![desk.file("Tides", 3), desk.file("Embers", 4)];
    add_all(files, &desk.model, &mut desk.cx.clone()).await;
    let one = desk.read(|model| model.pictures().values().find(|own| own.name == "Tides 1").map(|own| own.id.clone())).unwrap();
    // A folder in its place: only this one can't be written.
    let file = desk.library().picture_file(&one);
    fs::remove_file(&file).unwrap();
    fs::create_dir_all(&file).unwrap();
    desk.undo();
    desk.assert_problem();
    assert!(desk.notice().unwrap().starts_with("Only a part of it is undone. Tides 1 "), "{:?}", desk.notice());
    assert_eq!(desk.count(), (before.0, before.1 + 1));
}

/// On disk already, only the model hasn't read it yet.
async fn what_was_here_before_the_files_stays(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let (tides, embers, library) = (desk.file("Tides", 3), desk.file("Embers", 4), desk.library());
    let mine = Bundle::read(&tides).unwrap();
    mine.pictures.iter().for_each(|picture| library.save_picture(picture).unwrap());
    mine.collections.iter().for_each(|collection| library.save_collection(collection).unwrap());
    let new = add_all(vec![tides, embers], &desk.model, &mut desk.cx.clone()).await;
    assert_eq!((new.collections.len(), desk.notice().as_deref()), (1, Some("Added 1 collection and 4 pictures")));
    desk.undo();
    assert_eq!(desk.notice().as_deref(), Some("Took it out again"));
    assert!(desk.read(|model| {
        let has_pictures = mine.pictures.iter().all(|own| model.picture(&own.id).is_some());
        has_pictures && mine.collections.iter().all(|own| model.collection(&own.id).is_some())
    }));
}

async fn a_shape_that_came_along_is_asked_about_next(cx: AsyncApp) {
    const PLAIN: &str =
        "// shape: Plain\n// by: Somebody\nstatic float4 plain(float2 u, constant P &q) { return float4(pal(q, u.x), 1); }\n";
    let desk = Desk::new(cx);
    let before = desk.count();
    let own = Own::checked("plain").unwrap();
    let theirs = WallpaperFolder::new(desk.folder.join("theirs"));
    theirs.save_shape("plain", PLAIN).unwrap();
    let recipe = Recipe::new(Base::Shape(ShapeKind::Own(own), Default::default()), Samples::pictures()[0].recipe.colors);
    let picture = freshcoat_kit::Picture::new("Theirs", recipe.clone());
    theirs.save_picture(&picture).unwrap();
    let file = desk.folder.join("Theirs.freshcoat");
    Bundle::gather(&theirs, std::slice::from_ref(&picture.id), &[]).write(&file).unwrap();

    let brought = look_into(vec![file.clone()], &desk.library());
    assert_eq!(brought[0].news().unwrap().shapes, ["Plain"], "it is said before anything is added");
    let sheet = desk.sheet(vec![file.clone()]);
    let closed = Rc::new(Cell::new(false));
    let (tell, heard) = (closed.clone(), sheet.clone());
    desk.cx.update(|cx| cx.subscribe(&heard, move |_, did, _| tell.set(tell.get() || matches!(did, SheetDid::Closed))).detach());
    let mut cx = desk.cx.clone();
    let title = || sheet.update(&mut desk.cx.clone(), |sheet, _| sheet.title());
    desk.until("it is read", || title() == "Theirs").await;
    sheet.update(&mut cx, ImportSheet::add);
    desk.until("it asks", || title() == "Use Plain?").await;
    assert!(desk.count() == (before.0, before.1 + 1) && !own.is_here() && !closed.get());
    sheet.update(&mut cx, ImportSheet::not_now);
    desk.until("it closes", || closed.get()).await;
    assert!(!own.is_here() && desk.library().shape_files().is_empty());
    assert!(desk.read(|model| model.lack(&recipe)).is_some_and(|lack| lack.waits));

    // The same file again has no news. The picture is where one can still say yes.
    let brought = look_into(vec![file], &desk.library());
    assert!(brought[0].news().is_none());
    closed.set(false);
    sheet.update(&mut cx, |sheet, cx| sheet.ask(vec![own], cx));
    assert_eq!(title(), "Use Plain?");
    sheet.update(&mut cx, ImportSheet::use_them);
    desk.until("it is used", || closed.get()).await;
    assert!(own.is_here() && desk.library().shape_file("plain").is_file());
    assert_eq!(desk.notice().as_deref(), Some("Plain is used now"));
}

fn support() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/lab/app/tests")
}

fn main() {
    if freshcoat_render::answer_try() {
        return;
    }
    let wanted = std::env::args().skip(1).find(|argument| !argument.starts_with('-')).unwrap_or_default();
    // SAFETY: no other thread is there yet.
    unsafe { std::env::set_var("FRESHCOAT_SUPPORT_DIR", support()) };
    gpui_platform::headless().run(move |cx| {
        freshcoat_render::set_up();
        cx.spawn(async move |cx| {
            let mut failed = 0;
            for (name, test) in TESTS.iter().filter(|(name, _)| name.contains(&wanted)) {
                let mut future = test(cx.clone());
                let done = std::future::poll_fn(|context| match catch_unwind(AssertUnwindSafe(|| future.as_mut().poll(context))) {
                    Ok(Poll::Pending) => Poll::Pending,
                    Ok(Poll::Ready(())) => Poll::Ready(true),
                    Err(_) => Poll::Ready(false),
                });
                let is_good = done.await;
                failed += i32::from(!is_good);
                println!("test {name} ... {}", if is_good { "ok" } else { "FAILED" });
            }
            std::fs::remove_dir_all(support()).ok();
            std::process::exit(i32::from(failed > 0));
        })
        .detach();
    });
}

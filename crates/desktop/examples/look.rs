//! What Freshcoat reads from this Mac, printed. It changes nothing: this process isn't Freshcoat.app, so it gets no `RealMac`.
//!
//! `cargo run -p freshcoat-desktop --example look`, and `-- 20` to also print what happens in the next 20 seconds.

use std::{error::Error, path::PathBuf, sync::Arc, time::Instant};

use freshcoat_desktop::{
    DesktopEngine, DesktopEvent, DesktopWorld, FolderWatcher, LiveWorld, LoginItem, MacAppearance, MacWallpapers, RealMac, accent,
    connected_displays,
};
use freshcoat_kit::{Date, Running, Showing, Starters, WallpaperFolder, adding};
use freshcoat_render::{PhotoShelf, PictureCache, ToneMeter, WallpaperRenderer};
use objc2_app_kit::NSApplication;
use objc2_foundation::{MainThreadMarker, NSDate, NSRunLoop};

fn main() -> Result<(), Box<dyn Error>> {
    assert!(RealMac::claim().is_none(), "only Freshcoat.app may change anything");
    let main = MainThreadMarker::new().ok_or("not on the main thread")?;
    // Without this macOS never says when Spaces or displays change.
    NSApplication::sharedApplication(main);
    let lab = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/lab/desktop/look");
    std::fs::remove_dir_all(&lab).ok();
    std::fs::create_dir_all(&lab)?;
    let folder = WallpaperFolder::new(lab.canonicalize()?);
    Starters::add(&folder)?;

    let mac = Arc::new(MacWallpapers::new(&folder));
    let shelf = Arc::new(PhotoShelf::new(folder.clone(), mac.clone()));
    let renderer = WallpaperRenderer::shared();
    let make = || {
        let meter = ToneMeter::new(folder.clone(), shelf.clone(), renderer.clone());
        let cache = PictureCache::new(shelf.clone(), renderer.clone(), folder.root.join("thumbnails"));
        LiveWorld::new(RealMac::claim(), Arc::new(cache), meter, || false)
    };
    let world = make();

    let displays = connected_displays();
    println!("full screen: {:?}", world.full_screen(&displays));
    for display in &displays {
        println!("{display:#?}\n  shows {:?}", world.shown(display));
    }
    println!("dark: {}, accent: {:?}, {:?}", MacAppearance::is_dark(), accent::current(), accent::current_setup());
    println!("login item: {:?}", LoginItem::status());

    let start = Instant::now();
    let scan = mac.scan(false);
    println!("macOS has {} wallpapers, {} of them as a file ({:?})", scan.items.len(), scan.files.len(), start.elapsed());
    for item in scan.items.iter().take(5) {
        println!("  {} ({}): {:?}, preview {:?}", item.title, item.id, scan.file(item), item.thumbnail);
    }
    if let Some(file) = scan.items.iter().find_map(|item| item.thumbnail.clone()) {
        let start = Instant::now();
        let preview = mac.preview(&file).map(|drawn| (drawn.width, drawn.height));
        println!("a preview: {preview:?} ({:?})", start.elapsed());
    }

    let (engine, events) = (DesktopEngine::new(folder.clone(), make()), make());
    let _events = events.watch(std::rc::Rc::new(|event: DesktopEvent| println!("{} {event:?}", Date::now())));
    let _watcher = FolderWatcher::new(&[&folder.pictures()], || println!("{} the pictures folder changed", Date::now()));
    let alarm = std::rc::Rc::new(|| println!("{} the alarm", Date::now()));
    println!("{} an alarm in half a second", Date::now());
    events.alarm(Some(adding(Date::now(), 0.5)), alarm);
    for display in &displays {
        println!("trying on {}: {:?}", display.name, engine.try_on_problem(&display.id).map(|problem| problem.to_string()));
    }
    engine.start();
    run(0.3);
    let picture = Starters::pictures().first().ok_or("no starters")?;
    folder.save_picture(picture)?;
    let mut state = folder.read_state();
    state.shared = Some(Running::new(Showing::Picture(picture.id.clone()), Date::now()));
    folder.save_state(&state)?;
    let seconds = std::env::args().nth(1).and_then(|seconds| seconds.parse().ok()).unwrap_or(3.0);
    run(seconds);
    for (id, display) in folder.read_status().ok_or("no round ended")?.displays {
        println!("{id}: {:?}, {:?}", display.slot, display.problem);
    }
    println!("own wallpapers remembered: {:?}", engine.own_wallpapers());
    Ok(())
}

fn run(seconds: f64) {
    NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(seconds));
}

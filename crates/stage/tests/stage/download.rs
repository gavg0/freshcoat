//! A download of one of macOS's wallpapers that comes in while no Stage is open, from a server on this Mac.

use std::{
    cell::Cell,
    fs,
    io::{self, Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
    thread,
    time::Duration,
};

use freshcoat_desktop::{DownloadState, WallpaperCatalogAsset};
use freshcoat_kit::{Mode, PhotoBaseSource};
use freshcoat_model::{
    WallpaperModel,
    fixtures::{self, Fixture},
};
use freshcoat_stage::{load_mac, mac_state};
use gpui::{AppContext, AsyncApp, Entity};

const ID: &str = "Walk 1";

/// The zip Apple would send: `AssetData` with the picture in it.
fn zipped(model: &WallpaperModel, at: &Path) -> io::Result<PathBuf> {
    fixtures::photo_file(model, "starter-slow-halo", &at.join("sent/AssetData/Walk.heic"))?;
    let zip = at.join("sent.zip");
    let done = Command::new("/usr/bin/ditto").args(["-c", "-k"]).args([&at.join("sent"), &zip]).status()?;
    if done.success() { Ok(zip) } else { Err(io::Error::other("ditto made no zip")) }
}

fn sha1(file: &Path) -> io::Result<Vec<u8>> {
    let said = Command::new("/usr/bin/shasum").args(["-a", "1"]).arg(file).output()?.stdout;
    let digits = String::from_utf8_lossy(&said);
    Ok((0..20).filter_map(|at| u8::from_str_radix(digits.get(2 * at..2 * at + 2)?, 16).ok()).collect())
}

/// Answers `times` with the file, each a little late.
fn serve(file: &Path, times: usize) -> io::Result<String> {
    let bytes = fs::read(file)?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = format!("http://{}/wallpaper.zip", listener.local_addr()?);
    thread::spawn(move || {
        for mut stream in listener.incoming().take(times).flatten() {
            _ = stream.read(&mut [0; 4096]);
            thread::sleep(Duration::from_millis(100));
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", bytes.len());
            stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(&bytes)).ok();
        }
    });
    Ok(address)
}

fn is_it(model: &WallpaperModel, id: &str) -> bool {
    let photo = model.picture(id).and_then(|picture| picture.recipe.photo());
    photo.is_some_and(|photo| photo.source == PhotoBaseSource::Mac(ID.into()))
}

fn is_kept(model: &WallpaperModel) -> bool {
    model.pictures().keys().any(|id| is_it(model, id))
}

/// Waits until the badge is gone. At every change on the way there the picture has to be there by then.
async fn until_there(model: &Entity<WallpaperModel>, cx: &AsyncApp) {
    let is_through = Rc::new(Cell::new(None));
    let seen = is_through.clone();
    let _watching = cx.update(|cx| {
        cx.observe(model, move |model, cx| {
            let model = model.read(cx);
            match mac_state(model, ID, cx) {
                Some(DownloadState::Failed(why)) => panic!("{why}"),
                None if seen.get().is_none() => seen.set(Some(is_kept(model))),
                _ => {}
            }
        })
    });
    for _ in 0..4000 {
        if let Some(is_kept) = is_through.get() {
            assert!(is_kept, "the badge went before the picture was there");
            return;
        }
        cx.background_executor().timer(Duration::from_millis(5)).await;
    }
    panic!("the download never came");
}

pub async fn a_download_comes_in_without_its_page(cx: AsyncApp) {
    for mode in [Mode::Interval, Mode::Sun] {
        let model = cx.update(|cx| Fixture { showing: None, has_mac_wallpapers: false, ..Fixture::default() }.model(cx));
        let (asset, id) = cx.clone().update_entity(&model, |model, cx| {
            // Before the download, so that it can only be known from looking again.
            assert!(!model.mac.scan(false).files.contains_key(ID));
            let zip = zipped(model, &model.folder.root.join("server")).expect("a zip");
            let (sha1, size) = (sha1(&zip).expect("its sum"), fs::metadata(&zip).expect("its size").len());
            let asset = WallpaperCatalogAsset { id: ID.into(), url: serve(&zip, 1).expect("a server"), sha1, download_size: size };
            (asset, model.new_collection("Evening walk", Vec::new(), mode, cx).id)
        });
        cx.update(|cx| {
            load_mac(&model, &asset, &id, cx);
            assert!(matches!(mac_state(model.read(cx), ID, cx), Some(DownloadState::Loading(_))));
        });
        until_there(&model, &cx).await;
        cx.read_entity(&model, |model, _| {
            assert!(model.mac.known().is_some_and(|scan| scan.files.contains_key(ID)), "it was looked for again");
            let pictures = &model.collection(&id).expect("the collection").pictures;
            assert_eq!(pictures.iter().filter(|id| is_it(model, id)).count(), usize::from(mode != Mode::Sun), "{mode:?}");
        });
    }
}

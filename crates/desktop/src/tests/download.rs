use std::{
    cell::Cell,
    io::{Read, Write},
    net::TcpListener,
    thread,
};

use super::*;
use crate::{later::run_until, testing::scratch};

/// A zip as Apple packs them, made on the spot.
fn zip(dir: &Path, name: &str, ending: &str) -> PathBuf {
    let content = dir.join(format!("{name}-content"));
    fs::create_dir_all(content.join("AssetData")).unwrap();
    fs::write(content.join("AssetData").join(format!("{name}.{ending}")), b"picture").unwrap();
    let zip = dir.join(format!("{name}.zip"));
    let made = Command::new("/usr/bin/ditto").args(["-c", "-k"]).args([&content, &zip]).status().unwrap();
    assert!(made.success());
    zip
}

fn asset(id: &str, zip: &Path) -> WallpaperCatalogAsset {
    let sha1 = sha1_smol::Sha1::from(fs::read(zip).unwrap()).digest().bytes().to_vec();
    WallpaperCatalogAsset { id: id.into(), url: zip.to_string_lossy().into_owned(), sha1, download_size: 7 }
}

/// Takes the address for a file on this Mac. Nothing here goes to the network.
fn local(url: &str, target: PathBuf, _: u64, tell: Sender<Step>) {
    tell.try_send(Step::Loaded(0.5)).unwrap();
    let copied = fs::copy(url, target).map(|_| ()).map_err(|_| DownloadError::BadResponse(404));
    tell.try_send(Step::Done(copied)).unwrap();
}

fn finish(downloads: &MacDownloads, asset: &WallpaperCatalogAsset, storage: &Path) -> (Option<PathBuf>, Option<DownloadState>) {
    let found = Rc::new(RefCell::new(None));
    let put = found.clone();
    downloads.start(asset, storage, move |file| *put.borrow_mut() = Some(file));
    assert_eq!(downloads.state(&asset.id), Some(DownloadState::Loading(0.0)));
    run_until(|| !matches!(downloads.state(&asset.id), Some(DownloadState::Loading(_))));
    (found.take(), downloads.state(&asset.id))
}

fn left(storage: &Path) -> Vec<String> {
    let mut names: Vec<_> =
        fs::read_dir(storage.join("macOS")).unwrap().map(|file| file.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

#[test]
fn a_download_ends_as_a_file_in_the_library() {
    let dir = scratch("download");
    let calls = Rc::new(Cell::new(0));
    let counted = calls.clone();
    let downloads = MacDownloads::with(local, move || counted.set(counted.get() + 1));
    let peak = asset("Peak", &zip(&dir, "whatever", "heic"));
    let (file, state) = finish(&downloads, &peak, &dir);
    assert_eq!((file, state), (Some(dir.join("macOS/Peak.heic")), None));
    // Half of it, then done.
    assert_eq!(calls.get(), 2);
    assert_eq!(fs::read(dir.join("macOS/Peak.heic")).unwrap(), b"picture");
    // Again: the new one takes the old one's place, and nothing else stays.
    assert_eq!(finish(&downloads, &peak, &dir).1, None);
    assert_eq!(left(&dir), ["Peak.heic"]);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn what_goes_wrong_is_said_and_can_be_tried_again() {
    let dir = scratch("download-fails");
    let downloads = MacDownloads::with(local, || {});
    let good = asset("Peak", &zip(&dir, "good", "heic"));
    let failed = |text: &str| (None, Some(DownloadState::Failed(text.into())));

    let changed = WallpaperCatalogAsset { sha1: vec![0; 20], ..good.clone() };
    assert_eq!(finish(&downloads, &changed, &dir), failed("The file didn’t match macOS’s catalog."));
    let missing = WallpaperCatalogAsset { url: "/nowhere".into(), ..good.clone() };
    assert_eq!(finish(&downloads, &missing, &dir), failed("Apple’s server answered 404."));
    assert_eq!(finish(&downloads, &asset("Peak", &zip(&dir, "words", "txt")), &dir), failed("The download held no image."));
    fs::write(dir.join("broken.zip"), b"not a zip").unwrap();
    assert_eq!(finish(&downloads, &asset("Peak", &dir.join("broken.zip")), &dir), failed("The download couldn’t be unpacked."));
    assert!(left(&dir).is_empty());

    downloads.dismiss("Peak");
    assert_eq!(downloads.state("Peak"), None);
    assert_eq!(finish(&downloads, &good, &dir).1, None);
    assert_eq!(left(&dir), ["Peak.heic"]);
    fs::remove_dir_all(dir).ok();
}

/// A server on this Mac that sends `megabytes` slowly after this head. Says how many it got rid of.
fn serve(head: &'static str, megabytes: usize) -> (String, thread::JoinHandle<usize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/wallpaper.zip", listener.local_addr().unwrap());
    let sending = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        _ = stream.read(&mut [0; 4096]);
        _ = write!(stream, "HTTP/1.1 {head}\r\nConnection: close\r\n\r\n");
        let sends = |_: &usize| {
            thread::sleep(Duration::from_millis(20));
            stream.write_all(&vec![0; 1 << 20]).is_ok()
        };
        (0..megabytes).take_while(sends).count()
    });
    (address, sending)
}

#[test]
fn what_cannot_be_the_wallpaper_is_not_loaded_to_the_end() {
    let dir = scratch("download-stops");
    let downloads = MacDownloads::new(|| {});
    let cases = [
        ("404 Not Found\r\nContent-Length: 67108864", "Apple’s server answered 404."),
        ("200 OK\r\nContent-Length: 67108864", "The file didn’t match macOS’s catalog."),
        // It doesn't say how long it is.
        ("200 OK", "The file didn’t match macOS’s catalog."),
    ];
    for (head, said) in cases {
        let (url, sending) = serve(head, 64);
        let endless = WallpaperCatalogAsset { id: "Peak".into(), url, sha1: vec![0; 20], download_size: 1 << 20 };
        assert_eq!(finish(&downloads, &endless, &dir), (None, Some(DownloadState::Failed(said.into()))));
        let sent = sending.join().unwrap();
        assert!(sent < 32, "{head}: {sent} MB");
        assert!(left(&dir).is_empty());
    }
    fs::remove_dir_all(dir).ok();
}

#[test]
fn what_a_dead_freshcoat_was_loading_is_swept() {
    let dir = scratch("download-sweep");
    let mut dead = Command::new("/usr/bin/true").spawn().unwrap();
    dead.wait().unwrap();
    // SAFETY: only asks.
    let alive = unsafe { libc::getppid() };
    let kept = [format!(".loading-{}-0", std::process::id()), format!(".loading-{alive}-0"), "Peak.heic".to_owned()];
    for name in [format!(".loading-{}-3", dead.id()), ".loading-what".into()].iter().chain(&kept) {
        fs::create_dir_all(dir.join("macOS").join(name).join("unpacked")).unwrap();
    }
    MacDownloads::sweep(&dir);
    let mut kept = kept.to_vec();
    kept.sort();
    assert_eq!(left(&dir), kept);
    MacDownloads::sweep(&dir.join("nowhere"));
    fs::remove_dir_all(dir).ok();
}

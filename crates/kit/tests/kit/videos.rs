//! Photos that came from a video, with their loops: in the library and on their way through a file.

use crate::{
    Lab, date,
    film::{Film, film},
};
use freshcoat_kit::*;
use std::{fs, path::PathBuf};

const FRAME: &[u8] = b"\0\0\0\x18ftypheic a first frame";

fn name_of(photo: &PhotoBaseSource) -> &str {
    let PhotoBaseSource::File(name) = photo else { panic!() };
    name
}

/// One picture that moves and one that doesn't.
fn library(loop_of: &[u8]) -> Lab {
    let folder = Lab::open();
    let moving = folder.store_photo(FRAME, "heic").unwrap();
    fs::write(folder.video_place(&moving).unwrap(), loop_of).unwrap();
    let still = folder.store_photo(b"\x89PNG\r\n\x1a\nstill", "png").unwrap();
    for (id, source) in [("beach", moving), ("still", still)] {
        folder.save_picture(&Picture { id: id.into(), ..Picture::new(id, Recipe::plain(PhotoBase::new(source))) }).unwrap();
    }
    folder
}

fn export(folder: &Lab, pictures: &[&str]) -> PathBuf {
    let file = folder.root.join("a.freshcoat");
    let pictures: Vec<_> = pictures.iter().map(|id| (*id).to_owned()).collect();
    Bundle::gather(folder, &pictures, &[]).write(&file).unwrap();
    file
}

fn files(folder: PathBuf) -> usize {
    fs::read_dir(folder).map_or(0, |entries| entries.count())
}

/// The file with something else in its header.
fn changed(file: &[u8], change: impl Fn(String) -> String) -> Vec<u8> {
    let end = 18 + u64::from_le_bytes(file[10..18].try_into().unwrap()) as usize;
    let header = change(String::from_utf8(file[18..end].to_vec()).unwrap());
    [b"FRESHCOAT\n", &(header.len() as u64).to_le_bytes()[..], header.as_bytes(), &file[end..]].concat()
}

#[test]
fn a_video_travels_with_its_photo() {
    let (from, to) = (library(&film(b"frames")), Lab::open());
    let bundle = Bundle::read(&export(&from, &["beach", "still"])).unwrap();
    assert_eq!((bundle.photo_count(), bundle.video_count(), bundle.new_videos(&to), bundle.new_videos(&from)), (2, 1, 1, 0));
    assert!(bundle.bytes() > film(b"frames").len() as u64);
    let done = bundle.import(&to).unwrap();
    let photo = to.all_pictures().into_iter().find(|picture| picture.id == "beach").unwrap().recipe.photo().unwrap().source.clone();
    assert_eq!(done.new_videos, [name_of(&photo)]);
    assert_eq!(fs::read(to.video_of(&photo).unwrap()).unwrap(), film(b"frames"));
    assert_eq!(files(to.photos()), 3);
    assert!(bundle.import(&to).unwrap().new_videos.is_empty());
    assert!(bundle.import(&from).unwrap().new_videos.is_empty());
}

#[test]
fn only_a_file_with_videos_needs_the_newer_freshcoat() {
    let from = library(&film(b"frames"));
    let header = |pictures: &[&str]| String::from_utf8_lossy(&fs::read(export(&from, pictures)).unwrap()).into_owned();
    assert!(header(&["still"]).contains(r#"{"collections":[],"format":1,"#) && !header(&["still"]).contains("videos"));
    assert!(header(&["still", "beach"]).contains(r#""format":2,"#));
}

/// The hashes are filled in when the videos are written.
#[test]
fn the_file_says_the_right_hash_of_each_video() {
    let folder = library(&film(b"frames"));
    let still = folder.all_pictures().into_iter().find(|picture| picture.id == "still").unwrap();
    fs::write(folder.video_place(&still.recipe.photo().unwrap().source).unwrap(), film(b"others")).unwrap();
    let file = export(&folder, &["beach", "still"]);
    let text = String::from_utf8_lossy(&fs::read(&file).unwrap()).into_owned();
    assert!([b"frames", b"others"].iter().all(|frames| text.contains(&folder::sha256(&film(*frames)))) && !text.contains(&"0".repeat(64)));
    // What was read can be written again, and is the same file.
    let again = folder.root.join("b.freshcoat");
    Bundle::read(&file).unwrap().write(&again).unwrap();
    assert_eq!(fs::read(&file).unwrap(), fs::read(&again).unwrap());
}

/// Nothing would be added, so nothing is announced.
#[test]
fn a_video_of_a_picture_from_a_newer_freshcoat_isnt_counted() {
    let (from, to) = (library(&film(b"frames")), Lab::open());
    let whole = fs::read(export(&from, &["beach", "still"])).unwrap();
    let file = to.root.join("x.freshcoat");
    fs::write(&file, changed(&whole, |text| text.replace(r#""name":"beach""#, r#""name":7"#))).unwrap();
    let bundle = Bundle::read(&file).unwrap();
    assert_eq!((bundle.unreadable, bundle.pictures.len(), bundle.photo_count()), (1, 1, 1));
    assert_eq!((bundle.video_count(), bundle.new_videos(&to)), (0, 0));
    assert_eq!((bundle.import(&to).unwrap().pictures.len(), files(to.photos())), (1, 1));
}

#[test]
fn a_picture_that_stood_still_here_gets_its_video() {
    let (from, to) = (library(&film(b"frames")), library(&film(b"frames")));
    let photo = from.all_pictures()[0].recipe.photo().unwrap().source.clone();
    fs::remove_file(to.video_of(&photo).unwrap()).unwrap();
    let done = Bundle::read(&export(&from, &["beach"])).unwrap().import(&to).unwrap();
    assert_eq!((done.known, done.new_pictures.len(), done.new_videos.len()), (1, 0, 1));
    assert!(to.video_of(&photo).is_some());
}

#[test]
fn a_video_that_is_here_stays() {
    let (from, to) = (library(&film(b"theirs")), library(&film(b"mine")));
    let photo = to.all_pictures()[0].recipe.photo().unwrap().source.clone();
    assert!(Bundle::read(&export(&from, &["beach"])).unwrap().import(&to).unwrap().new_videos.is_empty());
    assert_eq!(fs::read(to.video_of(&photo).unwrap()).unwrap(), film(b"mine"));
}

#[test]
fn a_broken_or_a_wrong_video_adds_nothing() {
    let (from, to) = (library(&film(b"frames")), Lab::open());
    let whole = fs::read(export(&from, &["beach"])).unwrap();
    let file = to.root.join("x.freshcoat");
    let attempt = |bytes: &[u8]| {
        fs::write(&file, bytes).unwrap();
        let done = Bundle::read(&file).and_then(|bundle| bundle.import(&to));
        assert_eq!((files(to.pictures()), files(to.photos())), (0, 0));
        assert!(matches!(done, Err(BundleError::Damaged)), "{done:?}");
    };
    for back in 1..=film(b"frames").len() {
        let mut bytes = whole.clone();
        let index = bytes.len() - back;
        bytes[index] ^= 1;
        attempt(&bytes);
        attempt(&whole[..index]);
    }
    let photo = from.all_pictures()[0].recipe.photo().unwrap().source.clone();
    let name = name_of(&photo).to_owned();
    let video = |entry: &str| entry.find("\"videos\":[").map(|at| entry[at + 10..].split(']').next().unwrap().to_owned()).unwrap();
    // Of a photo that isn't in the file, twice, of somebody else's place, larger than anything.
    attempt(&changed(&whole, |text| {
        let entry = video(&text);
        text.replace(&entry, &entry.replace(&name, &format!("{}.heic", "a".repeat(64))))
    }));
    attempt(&changed(&whole, |text| {
        let entry = video(&text);
        text.replace(&entry, &format!("{entry},{entry}"))
    }));
    attempt(&changed(&whole, |text| {
        let entry = video(&text);
        text.replace(&entry, &entry.replace(&name, "../../x.heic"))
    }));
    attempt(&changed(&whole, |text| {
        let entry = video(&text);
        text.replace(&entry, &entry.replace("\"size\":", "\"size\":1844674407370955"))
    }));
}

/// Its hash is right, but nothing here could play it, or it would make macOS open other files.
#[test]
fn a_video_that_is_no_loop_adds_nothing() {
    for wrong in [Film { codec: b"avc1", ..Film::default() }, Film { is_elsewhere: true, ..Film::default() }] {
        let (from, to) = (library(&film(b"frames")), Lab::open());
        let whole = fs::read(export(&from, &["beach"])).unwrap();
        let (good, bad) = (film(b"frames"), wrong.bytes(b"frames"));
        let bytes = [&whole[..whole.len() - good.len()], &bad].concat();
        let bytes = changed(&bytes, |text| text.replace(&folder::sha256(&good), &folder::sha256(&bad)));
        let file = to.root.join("x.freshcoat");
        fs::write(&file, bytes).unwrap();
        let done = Bundle::read(&file).and_then(|bundle| bundle.import(&to));
        assert!(matches!(done, Err(BundleError::Damaged)));
        assert_eq!((files(to.pictures()), files(to.photos())), (0, 0));
    }
}

/// A half loop at home doesn't make a file nobody can import.
#[test]
fn a_broken_loop_stays_out_of_the_file() {
    let from = library(b"half a loop");
    let bundle = Bundle::read(&export(&from, &["beach"])).unwrap();
    assert_eq!((bundle.photo_count(), bundle.video_count()), (1, 0));
}

fn draft(folder: &Lab, ending: &str) -> PathBuf {
    fs::create_dir_all(folder.incoming()).unwrap();
    let file = folder.incoming().join(format!(".draft.{ending}"));
    fs::write(&file, "video").unwrap();
    file
}

#[test]
fn a_video_waits_until_its_loop_is_made() {
    let folder = Lab::open();
    let (one, two) = ("1".repeat(64), "2".repeat(64));
    assert!(folder.all_incoming().is_empty());
    folder.await_loop(&two, &draft(&folder, "mp4"), "Beach walk").unwrap();
    folder.await_loop(&one, &draft(&folder, "mov"), "Rain").unwrap();
    let found = folder.all_incoming();
    assert_eq!(found.iter().map(|video| video.note.name.as_str()).collect::<Vec<_>>(), ["Beach walk", "Rain"]);
    assert_eq!(found[0].file, folder.incoming().join(format!("{two}.mp4")));
    folder.note_incoming(&two, &IncomingNote { tries: 2, ..found[0].note.clone() }).unwrap();
    // One that was tried goes behind the others.
    assert_eq!(folder.all_incoming().iter().map(|video| video.note.tries).collect::<Vec<_>>(), [0, 2]);

    // What a Freshcoat that ended in the middle leaves.
    let left = [".x.mov.12-3.tmp", ".draft.mov", "x.trial", &format!("{}.json", "3".repeat(64))].map(|name| folder.incoming().join(name));
    for file in &left {
        fs::write(file, "{}").unwrap();
    }
    fs::create_dir(folder.incoming().join(".y.mov.1-1.tmp")).unwrap();
    folder.clear_incoming_drafts();
    assert_eq!((files(folder.incoming()), folder.all_incoming().len()), (4, 2));

    folder.forget_incoming(&two);
    assert_eq!((files(folder.incoming()), folder.all_incoming()[0].hash.as_str()), (2, one.as_str()));
    assert_eq!(incoming::bytes_in(&folder.root.join("nothing")), 0);
    assert!(incoming::bytes_in(&folder.incoming()) > 5);
}

#[test]
fn a_waiting_video_goes_with_its_photo() {
    let folder = Lab::open();
    let photo = folder.store_photo(FRAME, "heic").unwrap();
    let hash = name_of(&photo).split('.').next().unwrap().to_owned();
    folder.await_loop(&hash, &draft(&folder, "mov"), "Beach walk").unwrap();
    let start = date("2026-01-01T00:00:00Z");
    let sweep = |days: f64| folder.sweep_photos(adding(start, days * 86_400.0), photos::GRACE, &[]);
    assert!(sweep(0.0).is_empty() && sweep(6.0).is_empty() && folder.all_incoming().len() == 1);
    assert_eq!(sweep(7.0), [name_of(&photo)]);
    assert_eq!(files(folder.incoming()), 0);
}

#[test]
fn a_video_can_be_taken_off_its_photo() {
    let folder = library(&film(b"frames"));
    let photo = folder.all_pictures()[0].recipe.photo().unwrap().source.clone();
    folder.await_loop(name_of(&photo).split('.').next().unwrap(), &draft(&folder, "mov"), "Beach walk").unwrap();
    assert_eq!(folder.forget_videos([name_of(&photo), "../state.json", ""]), 1);
    assert!(folder.video_of(&photo).is_none() && folder.all_incoming().is_empty() && folder.photo_file(name_of(&photo)).is_some());
    assert_eq!(folder.forget_videos([name_of(&photo)]), 0);
}

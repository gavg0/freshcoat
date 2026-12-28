use crate::{Lab, date};
use freshcoat_kit::*;
use std::{collections::BTreeSet, fs, path::Path};

#[test]
fn documents_come_back_as_they_were() {
    let folder = Lab::open();
    assert!(Starters::add(&folder).unwrap());
    assert!(!Starters::add(&folder).unwrap());
    let ids = |pictures: &[Picture]| pictures.iter().map(|picture| picture.id.clone()).collect::<BTreeSet<_>>();
    assert_eq!(ids(&folder.all_pictures()), ids(Starters::pictures()));
    let first = folder.all_collections().into_iter().find(|collection| collection.id == "starter-blue-hour").unwrap();
    assert_eq!(first, Starters::collections()[0]);
    let mut state =
        DesktopState { shared: Some(Running::start(Showing::Collection(first.id.clone()))), separate: true, ..DesktopState::default() };
    let own = Running::start(Showing::Picture("a".into()));
    state.displays.insert("D".into(), DisplayMemory { name: "38-inch".into(), size: PixelSize::new(3840, 1600), running: Some(own) });
    folder.save_state(&state).unwrap();
    let back = folder.read_state();
    assert_eq!(back.running("D").unwrap().showing, Showing::Picture("a".into()));
    assert_eq!(back.running("unknown").unwrap().showing, Showing::Collection(first.id));
}

#[test]
fn a_photo_is_kept_once_under_its_content() {
    let folder = Lab::open();
    let first = folder.store_photo(b"some bytes", "png").unwrap();
    assert_eq!(folder.store_photo(b"some bytes", "png").unwrap(), first);
    let PhotoBaseSource::File(name) = first else { panic!() };
    assert_eq!(fs::read(folder.photo_file(&name).unwrap()).unwrap(), b"some bytes");
    folder.save_state(&DesktopState::default()).unwrap();
    assert!(folder.photo_file("../state.json").is_none() && folder.photo_file("nope.png").is_none() && folder.photo_file("").is_none());
}

#[test]
fn a_video_goes_with_its_photo() {
    let folder = Lab::open();
    let photo = folder.store_photo(b"first frame", "heic").unwrap();
    assert_eq!(folder.video_of(&photo), None);
    let video = folder.video_place(&photo).unwrap();
    fs::write(&video, b"frames").unwrap();
    let alone = folder.photos().join("0123.mov");
    fs::write(&alone, b"frames").unwrap();
    assert_eq!(folder.video_of(&photo), Some(video.clone()));
    assert_eq!(folder.video_place(&PhotoBaseSource::Mac("Big Sur".into())), None);
    assert_eq!(folder.video_place(&PhotoBaseSource::File("../state.json".into())), None);
    let PhotoBaseSource::File(name) = &photo else { panic!() };
    let mut draft = Recipe::plain(PhotoBase::new(photo.clone()));
    let start = date("2026-01-01T00:00:00Z");
    let sweep = |days: f64, also: &Recipe| folder.sweep_photos(adding(start, days * 86_400.0), photos::GRACE, &[also]);
    assert!(sweep(0.0, &draft).is_empty());
    assert_eq!(sweep(8.0, &draft), ["0123.mov"]);
    assert!(video.is_file() && !alone.exists());
    draft.photo_mut().unwrap().source = PhotoBaseSource::Mac("Big Sur".into());
    assert!(sweep(9.0, &draft).is_empty());
    assert_eq!(sweep(16.0, &draft), std::slice::from_ref(name));
    assert!(!video.exists());
}

#[test]
fn dates_sort_as_text() {
    let folder = Lab::open();
    let mut picture = Samples::pictures()[0].clone();
    picture.created_at = date("2001-09-09T01:46:40.25Z");
    let text = json::to_string(&picture).unwrap();
    assert!(text.contains(r#""createdAt":"2001-09-09T01:46:40.250Z""#));
    fs::create_dir_all(folder.pictures()).unwrap();
    fs::write(folder.picture_file("x"), text.replace("40.250Z", "40Z")).unwrap();
    assert_eq!(folder.all_pictures()[0].created_at, date("2001-09-09T01:46:40Z"));
}

#[test]
fn an_id_cannot_leave_the_folder() {
    let folder = Lab::open();
    for id in ["../state", "/etc/x", "", ".hidden", "a\0b", "a:b"] {
        let picture = Picture { id: id.into(), ..Samples::pictures()[0].clone() };
        assert!(folder.save_picture(&picture).is_err(), "{id:?}");
    }
    assert_eq!(fs::read_dir(&folder.root).unwrap().count(), 0);
}

#[test]
fn what_nobody_understands_is_put_aside() {
    let folder = Lab::open();
    assert!(!folder.state_is_unreadable());
    fs::write(folder.state(), "{\"shared\":7}").unwrap();
    assert!(folder.state_is_unreadable() && folder.read_state() == DesktopState::default());
    folder.set_state_aside().unwrap();
    assert!(!folder.state_is_unreadable() && folder.root.join("state-unreadable.json").exists());
    // One field of another shape doesn't cost the rest.
    fs::write(
        folder.state(),
        r#"{"shared":{"showing":{"collection":"c"},"since":"2026-12-09T16:27:03.250Z","heldLight":"dusk"},"tryOn":3,"place":{"name":1},"displays":null}"#,
    )
    .unwrap();
    let state = folder.read_state();
    let shared = state.shared.unwrap();
    assert_eq!((shared.showing, shared.offset, shared.held_light), (Showing::Collection("c".into()), 0, None));
    assert!(state.try_on.is_none() && state.place.is_none() && !folder.state_is_unreadable());
}

/// Only an id and when it was deleted, as a tool that syncs the folder may leave it.
#[test]
fn a_bare_tombstone_is_skipped() {
    let folder = Lab::open();
    fs::create_dir_all(folder.pictures()).unwrap();
    fs::write(
        folder.picture_file("gone"),
        r#"{"id":"gone","updatedAt":"2026-12-09T16:27:03.250Z","deletedAt":"2026-12-09T16:27:03.250Z"}"#,
    )
    .unwrap();
    assert!(folder.all_pictures().is_empty());
    assert!(folder.picture_file("gone").exists());
}

#[test]
fn status_keeps_its_form() {
    let mut status = DesktopStatus::new(Default::default(), date("2026-12-09T16:27:03.25Z"));
    let display = DesktopStatusDisplay {
        slot: Some(PictureSlot::lit("a", SunLight::Golden)),
        file: Some("/x/desktop/given.heic".into()),
        ..DesktopStatusDisplay::default()
    };
    status.displays.insert("D".into(), display);
    let text = json::to_string(&status).unwrap();
    assert_eq!(
        text,
        r#"{"at":"2026-12-09T16:27:03.250Z","canReadFocus":false,"displays":{"D":{"file":"/x/desktop/given.heic","slot":{"light":"golden","picture":"a"}}},"focusModes":[]}"#
    );
    assert_eq!(json::from_slice::<DesktopStatus>(text.as_bytes()).unwrap(), status);
}

fn photo_picture(folder: &WallpaperFolder, id: &str, bytes: &[u8]) -> (Picture, String) {
    let source = folder.store_photo(bytes, "png").unwrap();
    let PhotoBaseSource::File(name) = source.clone() else { panic!() };
    (Picture { id: id.into(), ..Picture::new("Photo", Recipe::plain(PhotoBase::new(source))) }, name)
}

#[test]
fn a_photo_nobody_uses_goes_after_a_week() {
    let folder = Lab::open();
    let day = 86_400.0;
    let start = date("2026-12-01T12:00:00Z");
    let (mut picture, used) = photo_picture(&folder, "a", b"used");
    let (_, loose) = photo_picture(&folder, "b", b"loose");
    let (draft, held) = photo_picture(&folder, "c", b"held");
    let (_, strange) = photo_picture(&folder, "d", b"strange");
    folder.save_picture(&picture).unwrap();
    fs::write(folder.picture_file("newer"), format!(r#"{{"hologram":"{strange}"}}"#)).unwrap();
    let sweep = |days: f64| folder.sweep_photos(adding(start, days * day), photos::GRACE, &[&draft.recipe]);
    assert!(sweep(0.0).is_empty() && sweep(6.9).is_empty());
    assert!(folder.root.join("unused-photos.json").exists());
    assert_eq!(sweep(7.0), std::slice::from_ref(&loose));
    assert!(folder.photo_file(&loose).is_none() && !folder.root.join("unused-photos.json").exists());

    // Gone for good and brought back: the week starts again.
    picture.created_at = start;
    picture.deleted_at = Some(start);
    folder.save_picture(&picture).unwrap();
    assert!(sweep(8.0).is_empty());
    picture.deleted_at = None;
    folder.save_picture(&picture).unwrap();
    assert!(sweep(16.0).is_empty());
    picture.deleted_at = Some(start);
    folder.save_picture(&picture).unwrap();
    assert!(sweep(17.0).is_empty() && sweep(23.0).is_empty());
    assert_eq!(sweep(24.0), [used]);
    assert!(folder.photo_file(&held).is_some() && folder.photo_file(&strange).is_some());
}

#[test]
fn a_photo_waits_as_long_as_its_picture_can_come_back() {
    let folder = Lab::open();
    let start = date("2026-12-01T12:00:00Z");
    let (mut picture, name) = photo_picture(&folder, "a", b"deleted");
    (picture.created_at, picture.deleted_at) = (adding(start, -86_400.0), Some(start));
    folder.save_picture(&picture).unwrap();
    let sweep = |days: f64| folder.sweep_photos(adding(start, days * 86_400.0), photos::GRACE, &[]);
    assert!([0.0, 8.0, 29.9].iter().all(|days| sweep(*days).is_empty()));
    assert!(!folder.root.join("unused-photos.json").exists(), "it is in use until then");
    assert!([30.0, 36.9].iter().all(|days| sweep(*days).is_empty()));
    assert_eq!(sweep(37.0), [name]);
}

#[test]
fn a_photo_goes_at_once_with_the_last_picture_of_it() {
    let folder = Lab::open();
    let (mut one, name) = photo_picture(&folder, "a", b"shared");
    let (mut other, _) = photo_picture(&folder, "b", b"shared");
    let video = folder.photos().join(&name).with_extension("mov");
    fs::write(&video, b"frames").unwrap();
    for picture in [&one, &other] {
        folder.save_picture(picture).unwrap();
    }
    let now = adding(one.created_at, 86_400.0);
    one.deleted_at = Some(one.created_at);
    folder.save_picture(&one).unwrap();
    folder.let_go_of_photos(std::slice::from_ref(&one), now, &[]);
    assert!(folder.photo_file(&name).is_some(), "the other one shows it");
    other.deleted_at = Some(adding(other.created_at, 5.0));
    folder.save_picture(&other).unwrap();
    folder.let_go_of_photos(std::slice::from_ref(&one), now, &[]);
    assert!(folder.photo_file(&name).is_some(), "the other one can come back");
    other.deleted_at = Some(other.created_at);
    folder.save_picture(&other).unwrap();
    folder.let_go_of_photos(&[one, other], now, &[]);
    assert!(folder.photo_file(&name).is_none() && !video.exists());
}

/// The same bytes under another ending share their video, also in a document that can't be read here.
#[test]
fn a_video_stays_for_the_photo_with_another_ending() {
    let folder = Lab::open();
    let (picture, name) = photo_picture(&folder, "a", b"shared");
    let video = folder.photos().join(&name).with_extension("mov");
    fs::write(&video, b"frames").unwrap();
    fs::write(folder.draft(), format!(r#"{{"photo":"{}"}}"#, name.replace(".png", ".jpeg"))).unwrap();
    folder.let_go_of_photos(std::slice::from_ref(&picture), picture.created_at, &[]);
    assert!(video.exists());
    fs::remove_file(folder.draft()).unwrap();
    folder.let_go_of_photos(&[picture], date("2026-12-01T12:00:00Z"), &[]);
    assert!(!video.exists());
}

#[test]
fn a_clock_that_was_ahead_once_keeps_no_photo() {
    let folder = Lab::open();
    let (_, loose) = photo_picture(&folder, "b", b"loose");
    let start = date("2026-12-25T12:00:00Z");
    let sweep = |days: f64| folder.sweep_photos(adding(start, days * 86_400.0), photos::GRACE, &[]);
    assert!([365.0, 0.0, 1.0, 6.9].iter().all(|days| sweep(*days).is_empty()));
    assert_eq!(sweep(7.0), [loose]);
}

/// Documents as they are in libraries, byte for byte. The five here are untouched starters; `FRESHCOAT_CHECK_LIBRARY` names
/// a whole library to look through, read only.
#[test]
fn real_documents_are_written_as_they_were() {
    fn check<T: serde::Serialize + serde::de::DeserializeOwned>(folder: &Path) -> (usize, Vec<String>) {
        let (mut same, mut different) = (0, Vec::new());
        for file in fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()) {
            let bytes = fs::read(&file).unwrap();
            match json::from_slice::<T>(&bytes) {
                Ok(document) if json::to_vec(&document).unwrap() == bytes => same += 1,
                _ => different.push(file.file_name().unwrap().display().to_string()),
            }
        }
        (same, different)
    }
    let own = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    assert_eq!(check::<Picture>(&own.join("pictures")), (3, vec![]));
    assert_eq!(check::<WallpaperCollection>(&own.join("collections")), (2, vec![]));
    if let Some(library) = std::env::var_os("FRESHCOAT_CHECK_LIBRARY") {
        let library = Path::new(&library);
        println!("pictures {:?}", check::<Picture>(&library.join("pictures")));
        println!("collections {:?}", check::<WallpaperCollection>(&library.join("collections")));
        println!(
            "state {:?}",
            fs::read(library.join("state.json"))
                .ok()
                .map(|bytes| { json::to_vec(&json::from_slice::<DesktopState>(&bytes).unwrap()).unwrap() == bytes })
        );
    }
}

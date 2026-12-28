//! That no photo and no video goes which somebody still wants, and nothing stays behind that nobody does.

use crate::{Lab, date, film::film};
use freshcoat_kit::*;
use std::{
    fs::{self, File, Permissions},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::RwLock,
    time::{Duration, SystemTime},
};

const FRAME: &[u8] = b"\0\0\0\x18ftypheic a first frame";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\nstill";

/// Until it is dropped, the file or folder has these rights.
struct Shut(PathBuf);

impl Shut {
    fn new(place: PathBuf, rights: u32) -> Self {
        fs::set_permissions(&place, Permissions::from_mode(rights)).unwrap();
        Self(place)
    }
}

impl Drop for Shut {
    fn drop(&mut self) {
        fs::set_permissions(&self.0, Permissions::from_mode(0o755)).unwrap();
    }
}

fn name_of(photo: &PhotoBaseSource) -> &str {
    let PhotoBaseSource::File(name) = photo else { panic!() };
    name
}

fn picture(id: &str, photo: &PhotoBaseSource) -> Picture {
    Picture { id: id.into(), ..Picture::new(id, Recipe::plain(PhotoBase::new(photo.clone()))) }
}

fn sweep(folder: &WallpaperFolder, days: f64) -> Vec<String> {
    folder.sweep_photos(adding(date("2026-01-01T00:00:00Z"), days * 86_400.0), photos::GRACE, &[])
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

#[test]
fn a_video_stays_while_the_same_photo_has_another_ending() {
    let folder = Lab::open();
    let (kept, other) = (folder.store_photo(FRAME, "jpeg").unwrap(), folder.store_photo(FRAME, "jpg").unwrap());
    let mut shown = picture("a", &kept);
    folder.save_picture(&shown).unwrap();
    fs::write(folder.video_place(&kept).unwrap(), "frames").unwrap();
    let hash = name_of(&kept).split('.').next().unwrap();
    fs::create_dir_all(folder.incoming()).unwrap();
    fs::write(folder.incoming().join(format!("{hash}.mp4")), "video").unwrap();
    assert!(sweep(&folder, 0.0).is_empty());
    assert_eq!(sweep(&folder, 7.0), [name_of(&other)]);
    assert!(folder.video_of(&kept).is_some() && folder.all_incoming().len() == 1);

    folder.store_photo(FRAME, "jpg").unwrap();
    // For good.
    shown.deleted_at = Some(shown.created_at);
    folder.save_picture(&shown).unwrap();
    assert!(sweep(&folder, 8.0).is_empty());
    assert_eq!(sweep(&folder, 15.0), [name_of(&kept), name_of(&other)]);
    assert!(names(&folder.photos()).is_empty() && folder.all_incoming().is_empty());
}

#[test]
fn a_photo_that_comes_again_has_its_week_again() {
    let folder = Lab::open();
    let photo = folder.store_photo(PNG, "png").unwrap();
    assert!(sweep(&folder, 0.0).is_empty());
    // Dropped again, and no picture shows it yet.
    folder.store_photo(PNG, "png").unwrap();
    assert!(sweep(&folder, 8.0).is_empty());
    // The same after somebody took the file away in Finder.
    fs::remove_file(folder.photo_file(name_of(&photo)).unwrap()).unwrap();
    folder.store_photo(PNG, "png").unwrap();
    assert!(sweep(&folder, 16.0).is_empty() && sweep(&folder, 22.0).is_empty());
    assert_eq!(sweep(&folder, 23.0), [name_of(&photo)]);
}

#[test]
fn nothing_goes_when_a_document_cant_be_read() {
    let folder = Lab::open();
    let (shown, tried) = (folder.store_photo(PNG, "png").unwrap(), folder.store_photo(FRAME, "heic").unwrap());
    assert!(sweep(&folder, 0.0).is_empty());
    folder.save_picture(&picture("a", &shown)).unwrap();
    folder.save_picture(&picture("b", &tried)).unwrap();
    for (place, rights) in [(folder.pictures(), 0), (folder.pictures(), 0o311), (folder.picture_file("a"), 0)] {
        let shut = Shut::new(place, rights);
        assert!(sweep(&folder, 8.0).is_empty() && sweep(&folder, 30.0).is_empty());
        drop(shut);
        // Its week was over once: that is forgotten, too.
        assert_eq!(names(&folder.photos()).len(), 2);
    }
    fs::remove_file(folder.picture_file("b")).unwrap();
    for state in ["{\"tryOn\":", &format!("{{\"tryOn\":\"{}\"}}", name_of(&tried))] {
        assert!(sweep(&folder, 40.0).is_empty());
        fs::write(folder.state(), state).unwrap();
        let shut = state.ends_with(':').then(|| Shut::new(folder.state(), 0));
        assert!(sweep(&folder, 50.0).is_empty());
        drop(shut);
        fs::remove_file(folder.state()).unwrap();
    }
}

#[test]
fn half_an_import_doesnt_stay_forever() {
    let folder = Lab::open();
    folder.store_photo(PNG, "png").unwrap();
    for (name, days) in [(".old.tmp", 2), (".new.tmp", 0), (".DS_Store", 2)] {
        let file = File::create(folder.photos().join(name)).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(days * 86_400)).unwrap();
    }
    assert!(sweep(&folder, 0.0).is_empty());
    assert_eq!(names(&folder.photos())[..2], [".DS_Store", ".new.tmp"]);
    assert_eq!(names(&folder.photos()).len(), 3);
}

/// A picture that moves, one that doesn't, and a collection of both.
fn file() -> (Lab, Bundle) {
    let from = Lab::open();
    let (moving, still) = (from.store_photo(FRAME, "heic").unwrap(), from.store_photo(PNG, "png").unwrap());
    fs::write(from.video_place(&moving).unwrap(), film(b"frames")).unwrap();
    from.save_picture(&picture("beach", &moving)).unwrap();
    from.save_picture(&picture("still", &still)).unwrap();
    let shelf = WallpaperCollection { id: "shelf".into(), ..WallpaperCollection::new("Shelf", ["beach".into(), "still".into()]) };
    from.save_collection(&shelf).unwrap();
    let file = from.root.join("a.freshcoat");
    Bundle::gather(&from, &[], &["shelf".into()]).write(&file).unwrap();
    let bundle = Bundle::read(&file).unwrap();
    (from, bundle)
}

#[test]
fn a_failed_import_takes_back_what_nothing_shows() {
    let (from, bundle) = file();
    let to = Lab::open();
    let mine = to.store_photo(PNG, "png").unwrap();
    assert!(sweep(&to, 0.0).is_empty());
    fs::create_dir_all(to.pictures()).unwrap();
    let mut came = Imported::default();
    let shut = Shut::new(to.pictures(), 0o555);
    assert!(matches!(bundle.import_into(&to, &mut came), Err(BundleError::Io(_))));
    assert!(came.new_pictures.is_empty() && came.new_videos.is_empty());
    // What was here before stays, and its week began again when the file asked for it.
    assert_eq!(names(&to.photos()), [name_of(&mine)]);
    assert!(sweep(&to, 8.0).is_empty());
    drop(shut);

    // A picture that is here and stood still moves now, and that is said.
    let moving = to.store_photo(FRAME, "heic").unwrap();
    to.save_picture(&from.read::<Picture>(&from.picture_file("beach")).unwrap()).unwrap();
    let shut = Shut::new(to.pictures(), 0o555);
    assert!(bundle.import_into(&to, &mut came).is_err());
    assert_eq!((came.known, came.new_pictures.len(), &came.new_videos[..]), (1, 0, &[name_of(&moving).to_owned()][..]));
    assert!(to.video_of(&moving).is_some());
    drop(shut);
}

#[test]
fn a_half_import_keeps_what_its_pictures_show() {
    let (_from, bundle) = file();
    let to = Lab::open();
    fs::create_dir_all(to.collections()).unwrap();
    let _shut = Shut::new(to.collections(), 0o555);
    let mut came = Imported::default();
    assert!(bundle.import_into(&to, &mut came).is_err());
    assert_eq!((came.new_pictures.len(), came.new_collections.len(), came.new_videos.len()), (2, 0, 1));
    assert_eq!(names(&to.photos()).len(), 3);
}

/// Sweeping and importing at once, as Freshcoat's threads do it.
#[test]
fn a_photo_in_use_is_there_whoever_sweeps_meanwhile() {
    let (_from, bundle) = file();
    let to = Lab::open();
    // Held while sweeping, so that no week passes in the middle of it.
    let day = RwLock::new(0.0);
    let look = || sweep(&to, *day.read().unwrap());
    std::thread::scope(|scope| {
        let importing = scope.spawn(|| {
            for round in 0..60 {
                // The week of the last round's photos is over.
                *day.write().unwrap() = f64::from(round) * 8.0;
                bundle.import(&to).unwrap();
                for id in ["beach", "still"] {
                    let own: Picture = to.read(&to.picture_file(id)).unwrap();
                    assert!(to.photo_file(name_of(&own.recipe.photo().unwrap().source)).is_some(), "{id}, {round}");
                    fs::remove_file(to.picture_file(id)).unwrap();
                }
                look();
            }
        });
        while !importing.is_finished() {
            look();
            std::thread::sleep(Duration::from_micros(50));
        }
    });
}

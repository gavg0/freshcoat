use super::*;
use crate::{
    copies,
    own::{About, Build},
    proof::Failure,
    shelf::Shelf,
    stage::Stage,
    stand_by::{Came, came},
    swap::Handover,
};

const NAMES: [&str; 7] = ["main · a", "main · b", "main · c", "main · d", "main · e", "main · f", "main · g"];

fn local(name: &'static str) -> App {
    App { local: Some(name), ..App::default().version(OLD) }
}

fn build(name: &str) -> Build {
    Build { version: OLD, local: Some(built(name)) }
}

fn library(folder: &Folder) -> PathBuf {
    let library = folder.at("Freshcoat");
    fs::create_dir_all(library.join("pictures")).unwrap();
    fs::write(library.join("pictures/a.json"), "a").unwrap();
    fs::write(library.join("running"), "42").unwrap();
    library
}

#[test]
fn it_keeps_one_release_and_the_last_few_builds() {
    let folder = Folder::new();
    let (copy, shelf) = (folder.copy(""), Shelf::of(&library(&folder)));
    assert!(shelf.all().is_empty());
    for name in NAMES {
        shelf.put(&local(name).make(&folder.at("made")), &copy).unwrap();
        fs::remove_dir_all(folder.at("made")).unwrap();
    }
    shelf.put(&copy.app, &copy).unwrap();
    shelf.put(&copy.app, &copy).unwrap();
    let names = || shelf.all().iter().map(|kept| kept.build.to_string()).collect::<Vec<_>>();
    assert_eq!(names(), ["0.5.0", "main · g", "main · f", "main · e", "main · d", "main · c"]);
    shelf.put(&App::default().make(&folder.at("made")), &copy).unwrap();
    assert_eq!(names()[..2], ["0.5.1", "main · g"], "only the newest release");
    shelf.remove(&shelf.all()[1]);
    assert_eq!(names()[..2], ["0.5.1", "main · f"]);
    assert_eq!(fs::read_dir(folder.at("Freshcoat Versions")).unwrap().count(), 2 * 5, "two files each, and nothing else");
}

#[test]
fn only_the_same_app_gets_there_and_back() {
    let folder = Folder::new();
    let (copy, shelf) = (folder.copy(""), Shelf::of(&library(&folder)));
    let stranger = App { id: "org.example.other", ..local("main · a") }.make(&folder.at("stranger"));
    assert_eq!(shelf.put(&stranger, &copy).err(), Some(Failure::NotTheSame));

    let kept = shelf.put(&local("main · a").make(&folder.at("a")), &copy).unwrap();
    let take = || shelf.take_to(Stage::at(&folder.at("temporary")), &kept, copy.clone()).map(|ready| ready.to.clone());
    assert_eq!(take(), Ok(build("main · a")));
    assert!(!folder.at("temporary").exists(), "nothing of it stays unless it changes places");

    // Somebody else's app under the same name, and another build of ours.
    let file = folder.at("Freshcoat Versions").join(format!("{}.zip", kept.name()));
    zip(&stranger, &file);
    assert_eq!(take(), Err(Failure::NotTheSame));
    zip(&local("main · b").make(&folder.at("b")), &file);
    assert_eq!(take(), Err(Failure::NotTheSame));
    let ill = App { fails: true, ..local("main · a") }.make(&folder.at("ill"));
    zip(&ill, &file);
    assert_eq!(take(), Err(Failure::DoesNotRun));
}

/// They have the same version, so only the build says which of the two came up.
#[test]
fn a_build_and_its_release_are_told_apart() {
    let folder = Folder::new();
    let library = library(&folder);
    let write = |from: Build, to: Build, failed: Option<&str>| {
        let note = Handover::new(from, to, folder.at("Freshcoat.app"), folder.at("beside.app"));
        Handover { failed: failed.map(str::to_owned), ..note }.write(&Handover::file(&library)).unwrap();
    };
    let here = folder.at("Freshcoat.app");
    let (release, local) = (Build::from(OLD), build("main · a"));
    write(release.clone(), local.clone(), None);
    assert_eq!(came(&library, &local, &here), Some(Came::Newer { from: OLD }));
    write(release.clone(), local.clone(), Some("It didn’t open"));
    assert_eq!(came(&library, &release, &here), Some(Came::Back { to: local.clone(), why: "It didn’t open".into() }));
    write(local.clone(), release.clone(), None);
    assert_eq!(came(&library, &release, &here), Some(Came::Newer { from: OLD }));

    // As 0.5.0 left it.
    let note = serde_json::json!({ "from": "0.5.0", "to": "0.5.1", "app": here, "beside": here });
    let note: Handover = serde_json::from_value(note).unwrap();
    assert!(note.is_from(&OLD.into()) && note.is_to(&NEW.into()));
}

#[test]
fn an_app_says_that_it_is_a_build() {
    let folder = Folder::new();
    assert_eq!(About::of(&local("main · a").make(&folder.at("a"))).unwrap().which(), build("main · a"));
    assert_eq!(About::of(&App::default().make(&folder.at("b"))).unwrap().which(), NEW.into());
}

#[test]
fn copies_of_the_library() {
    let folder = Folder::new();
    let library = library(&folder);
    std::os::unix::net::UnixListener::bind(library.join("s")).ok();
    let made = copies::keep(&library, "before main: a/b").unwrap();
    assert!(made.file_name().unwrap().to_str().unwrap().ends_with(" before main- a-b"));
    assert_eq!(fs::read_to_string(made.join("pictures/a.json")).unwrap(), "a");
    assert!(!made.join("running").exists() && !made.join("s").exists());

    fs::write(library.join("pictures/a.json"), "changed").unwrap();
    assert_eq!(fs::read_to_string(made.join("pictures/a.json")).unwrap(), "a", "it doesn't follow");
    let names = copies::all(&library);
    copies::restore(&library, &names[0], &folder.at("nothing.app")).unwrap();
    assert_eq!(fs::read_to_string(library.join("pictures/a.json")).unwrap(), "a");
    assert!(copies::restore(&library, "../Freshcoat", &folder.at("nothing.app")).is_err());

    let before = copies::all(&library).into_iter().find(|name| name.ends_with("before going back")).unwrap();
    assert_eq!(fs::read_to_string(folder.at("Freshcoat Copies").join(before).join("pictures/a.json")).unwrap(), "changed");
    for at in 0..6 {
        copies::keep(&library, &format!("before {at}")).unwrap();
    }
    assert_eq!(copies::all(&library).len(), 5);
}

/// From a local build the releases are asked for, whatever their version. A release never says that it is a build.
#[test]
fn back_to_the_releases() {
    let (folder, key) = (Folder::new(), Key::new());
    let copy = ThisCopy { version: Version(0, 9, 0), local: Some(built("main · a")), ..folder.copy(key.public()) };
    let prove = |app: &App, name: &str| {
        let (file, signature) = (folder.at("new.zip"), folder.at("new.zip.minisig"));
        zip(&app.make(&folder.at(name)), &file);
        fs::write(&signature, key.sign(&file)).unwrap();
        fs::create_dir_all(folder.at("unpacked").join(name)).unwrap();
        crate::proof::prove(&copy, NEW, &file, &signature, &folder.at("unpacked").join(name)).map(drop)
    };
    assert_eq!(prove(&App::default(), "good"), Ok(()));
    assert_eq!(prove(&App::default().version(OLD), "other"), Err(Failure::NotNewer), "it said it was another one");
    assert_eq!(prove(&App { local: Some("main · b"), ..App::default() }, "build"), Err(Failure::NotTheSame));
}

use std::{cell::Cell, path::PathBuf, rc::Rc};

use super::*;
use crate::plist::tests::{dict, text};

fn space(id: i64, uuid: Option<&str>, kind: i64) -> Dict {
    let mut space = dict([("ManagedSpaceID", Value::Int(id)), ("type", Value::Int(kind))]);
    if let Some(uuid) = uuid {
        space.insert("uuid".into(), text(uuid));
    }
    space
}

fn display(id: &str, front: Option<&Dict>, spaces: &[&Dict]) -> Dict {
    let spaces = Value::List(spaces.iter().map(|space| Value::Dict((*space).clone())).collect());
    let mut display = dict([("Display Identifier", text(id)), ("Spaces", spaces)]);
    if let Some(front) = front {
        display.insert("Current Space".into(), Value::Dict(front.clone()));
    }
    display
}

#[test]
fn knows_full_screen_apps() {
    let front = dict([("ManagedSpaceID", Value::Int(7))]);
    let showing = |id: &str, kind: i64| display(id, Some(&front), &[&space(3, None, 0), &space(7, None, kind)]);
    let found = |spaces: &[Dict], displays: &[&str]| FrontSpace::full_screen_in(spaces, displays).into_iter().collect::<Vec<_>>();
    assert_eq!(found(&[showing("a", 4), showing("b", 0)], &["a", "b"]), ["a"]);
    assert_eq!(found(&[showing("Main", 4)], &["a", "b"]), ["a", "b"]);
    assert!(found(&[Dict::new()], &["a"]).is_empty());
}

#[test]
fn finds_the_desktops_behind() {
    let (first, second) = (space(1, Some(""), 0), space(2, Some("B"), 0));
    let (app, last) = (space(3, Some("C"), 4), space(4, Some("D"), 0));
    let all = [&first, &second, &app, &last];
    // The first desktop's UUID is empty, and a full-screen app has no picture.
    assert_eq!(FrontSpace::behind(&[display("a", Some(&second), &all)], "a"), ["", "D"]);
    assert_eq!(FrontSpace::behind(&[display("a", Some(&first), &all)], "a"), ["B", "D"]);
    assert_eq!(FrontSpace::behind(&[display("a", Some(&app), &all)], "a"), ["", "B", "D"]);
    // Shared Spaces are listed once, for every display.
    assert_eq!(FrontSpace::behind(&[display("Main", Some(&first), &all)], "b"), ["B", "D"]);
    let own = [display("a", Some(&first), &[&first, &second]), display("b", Some(&app), &[&app, &last])];
    assert_eq!(FrontSpace::behind(&own, "a"), ["B"]);
    assert_eq!(FrontSpace::behind(&own, "b"), ["D"]);
    assert!(FrontSpace::behind(&own, "c").is_empty());
    assert!(FrontSpace::behind(&[], "a").is_empty());
    // Not sure which one is in front: none is touched.
    assert!(FrontSpace::behind(&[display("a", None, &all)], "a").is_empty());
    let unnamed = [&first, &space(5, None, 0), &dict([("uuid", text("E"))])];
    assert!(FrontSpace::behind(&[display("a", Some(&first), &unnamed)], "a").is_empty());
}

/// Spaces that exist only here.
#[derive(Default)]
struct FakeSpaces {
    shown: RefCell<HashMap<String, Dict>>,
    written: RefCell<Vec<(String, Dict)>>,
    uptime: Cell<f64>,
}

impl FakeSpaces {
    fn showing(files: &[(&str, &str)]) -> Rc<Self> {
        let fake = Self::default();
        fake.uptime.set(100.0);
        for (space, path) in files {
            fake.shows(space, path);
        }
        Rc::new(fake)
    }

    fn shows(&self, space: &str, path: &str) {
        self.shown.borrow_mut().insert(space.to_owned(), dict([("ImageFilePath", text(path))]));
    }

    /// Until this is called, macOS names what was there before.
    fn catch_up(&self) {
        self.shown.borrow_mut().extend(self.written.borrow().iter().cloned());
    }
}

impl SpaceCalls for Rc<FakeSpaces> {
    fn list(&self) -> Vec<Dict> {
        let spaces = [space(0, Some(""), 0), space(1, Some("B"), 0), space(2, Some("C"), 0)];
        vec![display("a", Some(&spaces[1]), &spaces.iter().collect::<Vec<_>>())]
    }

    fn read(&self, _: CGDirectDisplayID, space: &str) -> Option<Dict> {
        self.shown.borrow().get(space).cloned()
    }

    fn write(&self, _: CGDirectDisplayID, space: &str, options: Dict) {
        self.written.borrow_mut().push((space.to_owned(), options));
    }

    fn uptime(&self) -> f64 {
        self.uptime.get()
    }
}

fn make(fake: &Rc<FakeSpaces>) -> DesktopSpaces {
    DesktopSpaces::new(Box::new(fake.clone()))
}

fn file(name: &str) -> PathBuf {
    PathBuf::from(format!("/tmp/freshcoat-tests/{name}.heic"))
}

#[test]
fn writes_only_where_another_picture_is() {
    // macOS hands paths back with links resolved.
    let fake = FakeSpaces::showing(&[("", "/private/tmp/freshcoat-tests/one.heic"), ("B", "/x.heic"), ("C", "/x.heic")]);
    make(&fake).spread(&file("one"), "a", 1);
    assert_eq!(fake.written.borrow().iter().map(|(space, _)| space.as_str()).collect::<Vec<_>>(), ["C"]);
    make(&fake).spread(&file("one"), "elsewhere", 2);
    assert_eq!(fake.written.borrow().len(), 1);
}

#[test]
fn a_reading_that_lags_doesnt_count() {
    let fake = FakeSpaces::showing(&[("", "/one.heic"), ("C", "/one.heic")]);
    let spaces = make(&fake);
    let count = || fake.written.borrow().len();
    spaces.spread(&file("two"), "a", 1);
    spaces.spread(&file("two"), "a", 1);
    assert_eq!(count(), 2);
    // Back before macOS says "two": it still names "one", which is on its way out.
    spaces.spread(&file("one"), "a", 1);
    assert_eq!(count(), 4);
    fake.catch_up();
    fake.uptime.set(102.0);
    spaces.spread(&file("one"), "a", 1);
    assert_eq!(count(), 4);
    // Changed in System Settings since.
    fake.shows("C", "/mine.heic");
    spaces.spread(&file("one"), "a", 1);
    assert_eq!(count(), 5);
}

#[test]
fn a_rotating_folder_ends_and_the_background_stays() {
    let background = Value::List(vec![Value::Real(0.25), Value::Real(0.5), Value::Real(0.75)]);
    let before = dict([
        ("ImageFilePath", text("/Pictures/a.heic")),
        ("ImageFileAlias", Value::Data(Vec::new())),
        ("NewImageFilePath", text("/Pictures/b.heic")),
        ("ChangePath", text("/Pictures")),
        ("NewChangePath", text("/Pictures")),
        ("ChooseFolderPath", text("/Pictures")),
        ("Change", text("TimeInterval")),
        ("ChangeTime", Value::Int(1800)),
        ("Random", Value::Bool(true)),
        ("Placement", text("Tiled")),
        ("BackgroundColor", background.clone()),
    ]);
    let path = text(&file("one").to_string_lossy());
    let filled = DesktopSpaces::filled(before, &file("one"));
    assert_eq!(filled, dict([("ImageFilePath", path.clone()), ("Placement", text("Crop")), ("BackgroundColor", background)]));
    assert_eq!(DesktopSpaces::filled(Dict::new(), &file("one")), dict([("ImageFilePath", path), ("Placement", text("Crop"))]));
}

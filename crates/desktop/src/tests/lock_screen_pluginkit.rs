//! Which copy of the extension macOS starts. Its tool is made up here: nothing on this Mac is registered.

use std::cell::{Cell, RefCell};

use super::*;

const OURS: &str = "/Applications/Freshcoat.app/Contents/Extensions/FreshcoatLive.appex";
const IMAGE: &str = "/Volumes/Freshcoat/Freshcoat.app/Contents/Extensions/FreshcoatLive.appex";

#[derive(Clone, Copy, PartialEq)]
enum Stays {
    No,
    /// macOS adds it again at once, as from a disk image that is open.
    Behind,
    /// And counts it as the newer one.
    InFront,
}

struct Known {
    path: &'static str,
    version: &'static str,
    stays: Stays,
}

/// macOS's list. The last one of the highest version is the one it takes.
struct FakeKit {
    copies: RefCell<Vec<Known>>,
    election: Cell<char>,
    /// What macOS says of the version in Applications once it has looked at it.
    version: &'static str,
    asked: RefCell<Vec<String>>,
}

impl FakeKit {
    fn new(election: char, copies: &[(&'static str, &'static str, Stays)]) -> Self {
        let copies = copies.iter().map(|(path, version, stays)| Known { path, version, stays: *stays }).collect();
        Self { copies: RefCell::new(copies), election: Cell::new(election), version: "0.3.0", asked: RefCell::default() }
    }

    fn line(&self, copy: &Known) -> String {
        format!("{}    {PROVIDER}({})\tA1B2\t2026-12-26 08:00:00 +0000\t{}\n", self.election.get(), copy.version, copy.path)
    }

    fn run(&self, tool: &str, arguments: &[&str]) -> Option<String> {
        if arguments.first() != Some(&"-m") {
            let what = if tool == TOOL { arguments.join(" ") } else { "lsregister".into() };
            self.asked.borrow_mut().push(what);
        }
        let mut copies = self.copies.borrow_mut();
        match arguments {
            ["-m", "-D", ..] => return Some(copies.iter().map(|copy| self.line(copy)).collect()),
            ["-m", ..] => return Some(copies.iter().max_by_key(|copy| copy.version).map(|copy| self.line(copy)).unwrap_or_default()),
            ["-r", path] => copies.retain(|copy| copy.path != *path || copy.stays != Stays::No),
            ["-a", path] => {
                assert_eq!(*path, OURS);
                copies.retain(|copy| copy.path != OURS);
                let at = copies.iter().position(|copy| copy.stays == Stays::InFront).unwrap_or(copies.len());
                copies.insert(at, Known { path: OURS, version: self.version, stays: Stays::No });
            }
            ["-e", "use", ..] => self.election.set('+'),
            _ => (),
        }
        Some(String::new())
    }

    fn register(&self, afresh: bool) -> Result<(), LockScreenRefusal> {
        let run = |tool: &str, arguments: &[&str]| self.run(tool, arguments);
        let app = Path::new("/Applications/Freshcoat.app");
        PluginKit { app, extension: Path::new(OURS), version: "0.3.0", run: &run, pause: &|_| () }.register(afresh)
    }

    fn asked(&self) -> Vec<String> {
        self.asked.take()
    }
}

#[test]
fn the_first_time_it_is_added_and_switched_on() {
    let kit = FakeKit::new(' ', &[]);
    assert_eq!(kit.register(true), Ok(()));
    assert_eq!(kit.asked(), [format!("-a {OURS}"), format!("-e use -i {PROVIDER}")]);
    // From then on there is nothing to do.
    assert_eq!((kit.register(false), kit.asked().len()), (Ok(()), 0));
}

#[test]
fn the_disk_image_it_was_dragged_from_may_stay_open() {
    let kit = FakeKit::new('+', &[(IMAGE, "0.3.0", Stays::Behind)]);
    assert_eq!(kit.register(true), Ok(()));
    assert_eq!(kit.asked(), [format!("-r {IMAGE}"), format!("-a {OURS}")]);
    // Where the image wins all the same, that is said and names what has to go.
    let kit = FakeKit::new('+', &[(IMAGE, "0.3.0", Stays::InFront)]);
    assert_eq!(kit.register(true), Err(LockScreenRefusal::OtherCopy("/Volumes/Freshcoat/Freshcoat.app".into())));
}

#[test]
fn an_old_copy_goes_and_a_newer_one_that_stays_is_said() {
    let old = "/Users/somebody/Downloads/Freshcoat.app/Contents/Extensions/FreshcoatLive.appex";
    let kit = FakeKit::new('+', &[(OURS, "0.3.0", Stays::No), (old, "0.2.0", Stays::No)]);
    assert_eq!(kit.register(false), Ok(()));
    assert_eq!(kit.copies.borrow().len(), 1);
    // Of several the one in the way is named.
    let kit = FakeKit::new('+', &[("/Volumes/Old/Freshcoat.app/x.appex", "0.2.0", Stays::Behind), (IMAGE, "0.4.0", Stays::Behind)]);
    assert_eq!(kit.register(false), Err(LockScreenRefusal::OtherCopy("/Volumes/Freshcoat/Freshcoat.app".into())));
    assert!(kit.asked().contains(&"lsregister".into()));
}

#[test]
fn another_build_of_the_same_version_is_added_again() {
    let kit = FakeKit::new('+', &[(OURS, "0.3.0", Stays::No)]);
    assert_eq!((kit.register(false), kit.asked().len()), (Ok(()), 0));
    assert_eq!((kit.register(true), kit.asked()), (Ok(()), vec![format!("-a {OURS}")]));
}

#[test]
fn one_the_user_switched_off_stays_off() {
    let kit = FakeKit::new('-', &[(OURS, "0.3.0", Stays::No)]);
    assert_eq!(kit.register(true), Err(LockScreenRefusal::SwitchedOff));
    assert!(!kit.asked().iter().any(|asked| asked.starts_with("-e")));
}

#[test]
fn one_macos_doesnt_take_is_said_without_its_words() {
    // It goes on seeing the version that was there before, or nothing at all.
    let kit = FakeKit { version: "0.2.9", ..FakeKit::new('+', &[]) };
    let Err(LockScreenRefusal::Because(why)) = kit.register(false) else { panic!("refused") };
    assert!(!why.contains("extension"), "{why}");
    assert_eq!(copies_known(&|_: &str, _: &[&str]| None), [format!("macOS doesn't know {PROVIDER}")]);
}

#[test]
fn a_mac_that_doesnt_say_which_one_it_takes_is_believed_when_there_is_only_ours() {
    let kit = FakeKit::new('+', &[(OURS, "(null)", Stays::No)]);
    let run = |tool: &str, arguments: &[&str]| kit.run(tool, arguments).filter(|_| arguments.contains(&"-D") || arguments[0] != "-m");
    let app = Path::new("/Applications/Freshcoat.app");
    assert_eq!(PluginKit { app, extension: Path::new(OURS), version: "0.3.0", run: &run, pause: &|_| () }.register(false), Ok(()));
}

#[test]
fn the_list_of_extensions_is_read() {
    let said = "+    dev.gavg.freshcoat.live(0.3.0)\tA1B2\t2026-12-26 08:00:00 +0000\t/Applications/Freshcoat.app/Contents/Extensions/FreshcoatLive.appex\n\
                -    dev.gavg.freshcoat.live(0.2.9)\tC3D4\t2026-12-25 08:00:00 +0000\t/Volumes/Fresh coat/Freshcoat.app/Contents/Extensions/FreshcoatLive.appex\n\
                \u{20}    dev.gavg.freshcoat.livelier(1)\tE5\t2026\t/Applications/Other.app\n (3 plug-ins)\n";
    let copies = read_list(said);
    assert_eq!(copies.len(), 2);
    assert_eq!((copies[0].version.as_deref(), copies[0].election), (Some("0.3.0"), Election::Use));
    assert!(copies[0].path.starts_with("/Applications/Freshcoat.app"));
    assert!(copies[1].election == Election::Ignore && copies[1].path.starts_with("/Volumes/Fresh coat"));
    assert!(read_list("  (no matches)\n").is_empty());
    // Outdone by another copy, and one chosen for a debugger.
    let election = |sign: char| read_list(&format!("{sign}    {PROVIDER}(0.3.0)\tA1\t2026\t/Freshcoat.appex\n"))[0].election;
    assert_eq!((election('='), election('!'), election('?')), (Election::Outdone, Election::Use, Election::None));
}

#[test]
fn a_tool_that_fails_says_nothing() {
    assert_eq!(run("/bin/echo", &["a b"]).as_deref(), Some("a b\n"));
    assert_eq!(run("/usr/bin/false", &[]), None);
    assert_eq!(run("/nowhere", &[]), None);
}

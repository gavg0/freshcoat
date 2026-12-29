//! What happens around the restart: the second process that watches the new version start, and what each version does with the
//! note about it.

use std::{
    fs,
    io::{self, Read, Write},
    os::unix::process::parent_id,
    path::Path,
    process::{Child, Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

use objc2_app_kit::NSRunningApplication;
use objc2_foundation::NSString;

use crate::{
    own::{About, Build, own_app, own_build, own_version},
    proof::well,
    release::Version,
    stage::Stage,
    start_over::{self, START_OVER},
    swap::{Handover, exchange},
};

/// Asks a program who it is. Every later version has to answer it, or none before it will ever change places with that one.
pub(crate) const WELL: &str = "--are-you-well";
pub(crate) const STAND_BY: &str = "--stand-by";
pub(crate) const READY: &str = "ready";

/// Whether this process was only started to be asked something. Comes before everything else the program does.
pub fn answer() -> bool {
    let words: Vec<_> = std::env::args_os().skip(1).collect();
    match words.first().and_then(|word| word.to_str()) {
        Some(WELL) => println!("{}", well(own_version())),
        Some(STAND_BY) => {
            let Some(note) = words.get(1) else { return true };
            after_the_first();
            watch(Path::new(note), &ThisMac, PATIENCE);
        }
        Some(START_OVER) => {
            if after_the_first() {
                start_over::go();
            }
        }
        _ => return false,
    }
    true
}

/// Waits until the process that started this one is gone. False when it goes on for some reason.
fn after_the_first() -> bool {
    let old = parent_id().cast_signed();
    println!("{READY}");
    io::stdout().flush().ok();
    // Ends with the process that holds the other side, however that one ends.
    io::copy(&mut io::stdin().take(1 << 10), &mut io::sink()).ok();
    // macOS takes a moment longer to notice, and until then it would only bring the old one to the front.
    is_gone(old, Duration::from_secs(10))
}

/// How long a new version may take until it says that it is up. The first start of a new program is a slow one.
pub(crate) const PATIENCE: Duration = Duration::from_secs(60);

/// How the stand-by opens and ends an app. Tests bring their own.
pub(crate) trait Mac {
    /// Opens it and stays with it.
    fn try_out(&self, app: &Path) -> Box<dyn Started>;
    fn open(&self, app: &Path);
    /// Ends it, whatever it is doing.
    fn end(&self, app: &Path);
}

pub(crate) trait Started {
    fn ended(&mut self) -> Option<Ended>;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Ended {
    Closed,
    /// macOS couldn't open it.
    NotOpened,
}

/// So often it is opened when macOS says that it can't.
const TRIES: usize = 3;

#[derive(Debug, PartialEq)]
pub(crate) enum End {
    /// They never changed places.
    Nothing,
    Up,
    Back,
}

pub(crate) fn watch(note: &Path, mac: &dyn Mac, patience: Duration) -> End {
    let Some(mut handover) = Handover::read(note) else { return End::Nothing };
    if About::of(&handover.app).is_none_or(|about| !handover.is_to(&about.which())) {
        return End::Nothing;
    }
    let is_up = || Handover::read(note).is_none_or(|now| now.target() != handover.target());
    let mut started = mac.try_out(&handover.app);
    let (begin, mut tries) = (Instant::now(), 1);
    let why = loop {
        if is_up() {
            return End::Up;
        }
        match started.ended() {
            Some(Ended::Closed) => {
                // Whoever quits it at once lets it say so first.
                sleep(Duration::from_millis(300).min(patience));
                break "It closed again right away";
            }
            Some(Ended::NotOpened) if tries == TRIES => break "It didn’t open",
            Some(Ended::NotOpened) => {
                tries += 1;
                sleep(Duration::from_secs(1).min(patience / 10));
                started = mac.try_out(&handover.app);
            }
            None => {}
        }
        if begin.elapsed() > patience {
            break "It didn’t open";
        }
        sleep(Duration::from_millis(50));
    };
    if !is_up() {
        mac.end(&handover.app);
        if !is_up() {
            let back = exchange(&handover.app, &handover.beside);
            // Only now: the note never says that the old one is back while it isn't.
            handover.failed = Some(why.into());
            handover.write(note).ok();
            // Should even that fail, the old one still works from where it lies.
            mac.open(if back.is_ok() { &handover.app } else { &handover.beside });
            return End::Back;
        }
        // It came up in the last moment, and has just been ended for being late.
        mac.open(&handover.app);
    }
    End::Up
}

pub(crate) struct ThisMac;

/// Ends the app that lies there, if it runs.
pub(crate) fn quit(app: &Path) {
    ThisMac.end(app);
}

pub(crate) fn open_app(app: &Path) {
    ThisMac.open(app);
}

/// `open -W` lives as long as the app it opened. Ending it leaves the app alone.
struct Opened(Option<Child>);

impl Started for Opened {
    fn ended(&mut self) -> Option<Ended> {
        match self.0.as_mut().map(Child::try_wait) {
            Some(Ok(None)) => None,
            Some(Ok(Some(status))) if status.success() => Some(Ended::Closed),
            _ => Some(Ended::NotOpened),
        }
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        if let Some(open) = &mut self.0 {
            open.kill().ok();
            open.wait().ok();
        }
    }
}

fn open() -> Command {
    let mut open = Command::new("/usr/bin/open");
    // A new one in any case: another copy with the same id may be running from somewhere else.
    open.arg("-n").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    open
}

impl Mac for ThisMac {
    fn try_out(&self, app: &Path) -> Box<dyn Started> {
        Box::new(Opened(open().arg("-W").arg(app).spawn().ok()))
    }

    fn open(&self, app: &Path) {
        open().arg(app).status().ok();
    }

    fn end(&self, app: &Path) {
        let Some(about) = About::of(app) else { return };
        let all = NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(&about.id));
        let here = |running: &NSRunningApplication| {
            running.bundleURL().and_then(|url| url.to_file_path()).is_some_and(|path| path.canonicalize().is_ok_and(|path| path == app))
        };
        for running in all.iter().filter(|running| here(running)) {
            let process = running.processIdentifier();
            // Asked first: one that only took very long can still say that it is up.
            running.terminate();
            if !is_gone(process, Duration::from_secs(4)) {
                running.forceTerminate();
                is_gone(process, Duration::from_secs(5));
            }
        }
    }
}

/// Waits until a process has ended and macOS knows it.
fn is_gone(process: i32, patience: Duration) -> bool {
    let begin = Instant::now();
    loop {
        // SAFETY: signal 0 only asks whether it is still there.
        let is_there = process > 0 && unsafe { libc::kill(process, 0) } == 0;
        if !is_there && NSRunningApplication::runningApplicationWithProcessIdentifier(process).is_none() {
            return true;
        }
        if begin.elapsed() > patience {
            return false;
        }
        sleep(Duration::from_millis(50));
    }
}

/// What came of an update, for the version that runs now.
#[derive(Clone, Debug, PartialEq)]
pub enum Came {
    /// This is the new version.
    Newer { from: Version },
    /// The new one didn't start, so this one is back.
    Back { to: Build, why: String },
}

/// Read once when Freshcoat starts.
pub fn came_up(library: &Path) -> Option<Came> {
    came(library, &own_build(), &own_app())
}

pub(crate) fn came(library: &Path, own: &Build, here: &Path) -> Option<Came> {
    let note = Handover::file(library);
    if !note.exists() {
        return None;
    }
    match Handover::read(&note) {
        // It stays until `alive`: the stand-by waits for that.
        Some(handover) if handover.is_to(own) => Some(Came::Newer { from: handover.from }),
        Some(handover) => {
            put_away(&note, &handover, here);
            let (is_ours, to) = (handover.is_from(own), handover.target());
            Some(Came::Back { to, why: handover.failed.filter(|_| is_ours)? })
        }
        None => {
            fs::remove_file(note).ok();
            None
        }
    }
}

/// The new version is up. The old one isn't needed any more.
pub fn alive(library: &Path) {
    is_alive(library, &own_build(), &own_app());
}

pub(crate) fn is_alive(library: &Path, own: &Build, here: &Path) {
    let note = Handover::file(library);
    if let Some(handover) = Handover::read(&note).filter(|handover| handover.is_to(own)) {
        put_away(&note, &handover, here);
    }
}

/// The other one is thrown away, unless it is the one that runs here: then it could not go back.
fn put_away(note: &Path, handover: &Handover, here: &Path) {
    fs::remove_file(note).ok();
    if !is_same(&handover.beside, here) {
        Stage::clear(&handover.beside);
    }
}

fn is_same(one: &Path, other: &Path) -> bool {
    one == other || one.canonicalize().is_ok_and(|one| other.canonicalize().is_ok_and(|other| one == other))
}

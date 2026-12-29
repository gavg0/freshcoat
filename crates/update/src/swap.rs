//! Changing places. Both apps are whole folders on one disk, and macOS exchanges them in a single step: at no moment is one of
//! them missing, not even when the power goes.

use std::{
    ffi::{CString, OsStr},
    fs::{self, File},
    io::{self, BufRead, BufReader},
    os::unix::{ffi::OsStrExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::SystemTime,
};

use serde::{Deserialize, Serialize};

use crate::{
    copies,
    own::{About, Build, Local},
    proof::{Failure, Ready},
    release::Version,
    shelf::Shelf,
    stand_by::{End, PATIENCE, READY, STAND_BY, ThisMac, open_app, quit, watch},
};

/// Left in the library while an update is under way. It goes when the new version is up, or when the old one has read why it is
/// back.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Handover {
    pub from: Version,
    pub to: Version,
    /// Versions before 0.6 know nothing of these two, and go by the versions alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_local: Option<Local>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_local: Option<Local>,
    /// Where Freshcoat lives.
    pub app: PathBuf,
    /// Where the other one lies: the new one before they change places, the old one afterwards.
    pub beside: PathBuf,
    /// Why the new one had to go again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed: Option<String>,
}

impl Handover {
    pub fn new(from: Build, to: Build, app: PathBuf, beside: PathBuf) -> Self {
        Self { from: from.version, to: to.version, from_local: from.local, to_local: to.local, app, beside, failed: None }
    }

    pub fn is_from(&self, build: &Build) -> bool {
        self.from == build.version && self.from_local == build.local
    }

    pub fn is_to(&self, build: &Build) -> bool {
        self.to == build.version && self.to_local == build.local
    }

    pub fn target(&self) -> Build {
        Build { version: self.to, local: self.to_local.clone() }
    }

    pub fn file(library: &Path) -> PathBuf {
        library.join("updating.json")
    }

    pub fn read(file: &Path) -> Option<Self> {
        serde_json::from_slice(&fs::read(file).ok()?).ok()
    }

    pub fn write(&self, file: &Path) -> io::Result<()> {
        let draft = file.with_extension("json.new");
        fs::write(&draft, serde_json::to_vec_pretty(self)?)?;
        fs::rename(draft, file)
    }
}

pub(crate) fn exchange(one: &Path, other: &Path) -> io::Result<()> {
    let path = |path: &Path| CString::new(path.as_os_str().as_bytes()).map_err(io::Error::other);
    let (from, to) = (path(one)?, path(other)?);
    // SAFETY: two paths that end in a zero.
    if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_SWAP) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // Otherwise the Finder goes on showing what it knew about the other one.
    File::open(one).and_then(|app| app.set_modified(SystemTime::now())).ok();
    Ok(())
}

/// Another process of this program that goes on when this one ends, and hears it by the end of its input.
pub(crate) fn second(words: &[&OsStr]) -> io::Result<Child> {
    // In a group of its own, or it would end together with the app.
    let mut second =
        Command::new(std::env::current_exe()?).args(words).process_group(0).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let mut line = String::new();
    let heard = second.stdout.take().map(|out| BufReader::new(out).read_line(&mut line));
    if heard.is_some_and(|heard| heard.is_ok()) && line.trim() == READY && matches!(second.try_wait(), Ok(None)) {
        return Ok(second);
    }
    second.kill().ok();
    second.wait().ok();
    Err(io::Error::other("nobody stood by"))
}

fn refused(error: io::Error) -> Failure {
    Failure::Refused(error.to_string())
}

impl Ready {
    /// Somebody chose another version: the one that goes is kept on the shelf, and the library is copied before a local build
    /// gets to it.
    pub fn switch(self, library: &Path) -> Result<(), Failure> {
        self.keep(library)?;
        self.change_places(library)
    }

    fn keep(&self, library: &Path) -> Result<(), Failure> {
        Shelf::of(library).put(&self.copy.app, &self.copy)?;
        if self.to.local.is_some() {
            copies::keep(library, &format!("before {}", self.to)).map_err(|error| Failure::NoCopy(error.to_string()))?;
        }
        Ok(())
    }

    /// The same from outside, for a Freshcoat that doesn't know how. Ends the one that runs and stays until the other one is up.
    /// Whatever goes wrong before they change places, the one that was ended is opened again.
    pub fn switch_from_outside(self, library: &Path) -> Result<bool, Failure> {
        let app = self.copy.app.clone();
        quit(&app);
        let note = Handover::file(library);
        let changed = self.keep(library).and_then(|()| {
            let handover = Handover::new(self.copy.build(), self.to.clone(), app.clone(), self.app.clone());
            handover.write(&note).and_then(|()| exchange(&app, &self.app)).map_err(refused)
        });
        if let Err(failure) = changed {
            fs::remove_file(&note).ok();
            open_app(&app);
            return Err(failure);
        }
        self.stage.stay();
        Ok(watch(&note, &ThisMac, PATIENCE) == End::Up)
    }

    /// Puts the new version into the place of this one. Blocks for a moment. After an `Ok` this process has to end: somebody
    /// stands by and opens the new one then.
    pub fn change_places(self, library: &Path) -> Result<(), Failure> {
        let note = Handover::file(library);
        let Self { copy, stage, app: beside, to } = self;
        if About::of(&copy.app).is_none_or(|about| about.which() != copy.build()) {
            return Err(Failure::Refused("somebody else has changed it meanwhile".into()));
        }
        let handover = Handover::new(copy.build(), to, copy.app.clone(), beside.clone());
        handover.write(&note).map_err(refused)?;
        let changed = second(&[STAND_BY.as_ref(), note.as_os_str()]).and_then(|mut stand_by| {
            let changed = exchange(&copy.app, &beside);
            if changed.is_err() {
                stand_by.kill().ok();
                stand_by.wait().ok();
            }
            // It hears that this process has ended by the end of this pipe.
            std::mem::forget(stand_by.stdin.take());
            changed
        });
        if let Err(error) = changed {
            fs::remove_file(&note).ok();
            return Err(refused(error));
        }
        stage.stay();
        Ok(())
    }
}

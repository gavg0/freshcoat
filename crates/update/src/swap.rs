//! Changing places. Both apps are whole folders on one disk, and macOS exchanges them in a single step: at no moment is one of
//! them missing, not even when the power goes.

use std::{
    ffi::CString,
    fs::{self, File},
    io::{self, BufRead, BufReader},
    os::unix::{ffi::OsStrExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::SystemTime,
};

use serde::{Deserialize, Serialize};

use crate::{
    own::About,
    proof::{Failure, Ready},
    release::Version,
    stand_by::{READY, STAND_BY},
};

/// Left in the library while an update is under way. It goes when the new version is up, or when the old one has read why it is
/// back.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Handover {
    pub from: Version,
    pub to: Version,
    /// Where Freshcoat lives.
    pub app: PathBuf,
    /// Where the other one lies: the new one before they change places, the old one afterwards.
    pub beside: PathBuf,
    /// Why the new one had to go again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed: Option<String>,
}

impl Handover {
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

impl Ready {
    /// Puts the new version into the place of this one. Blocks for a moment. After an `Ok` this process has to end: somebody
    /// stands by and opens the new one then.
    pub fn change_places(self, library: &Path) -> Result<(), Failure> {
        let refused = |error: io::Error| Failure::Refused(error.to_string());
        let note = Handover::file(library);
        let Self { copy, stage, app: beside, to } = self;
        if About::of(&copy.app).is_none_or(|about| about.version != copy.version) {
            return Err(Failure::Refused("somebody else has changed it meanwhile".into()));
        }
        let handover = Handover { from: copy.version, to, app: copy.app.clone(), beside: beside.clone(), failed: None };
        handover.write(&note).map_err(refused)?;
        let changed = std::env::current_exe().and_then(|own| {
            // In a group of its own, or it would end together with the app.
            let mut stand_by =
                Command::new(own).arg(STAND_BY).arg(&note).process_group(0).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
            let mut line = String::new();
            let heard = stand_by.stdout.take().map(|out| BufReader::new(out).read_line(&mut line));
            let is_ready = heard.is_some_and(|heard| heard.is_ok()) && line.trim() == READY;
            let changed = if is_ready && matches!(stand_by.try_wait(), Ok(None)) {
                exchange(&copy.app, &beside)
            } else {
                Err(io::Error::other("nobody stood by"))
            };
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

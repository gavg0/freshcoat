//! Loading a new version and proving, piece by piece, that it is Freshcoat, ours, newer, and that it runs on this Mac. The app
//! that runs is not touched by any of it.

use std::{
    fmt, fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

use freshcoat_desktop::offload;
use minisign_verify::{PublicKey, Signature};
use objc2_foundation::{NSOperatingSystemVersion, NSProcessInfo};

use crate::{
    load::load,
    own::{About, Build, ThisCopy},
    release::{Release, Version},
    stage::Stage,
    stand_by::WELL,
};

/// Why there is no new version now. In all of these the one that runs is still in its place.
#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    BrokeOff,
    Server(i64),
    NotLoaded(String),
    /// So many bytes are needed.
    NoRoom(u64),
    /// The signature over the file isn't ours, or the file isn't the signed one.
    NotOurs,
    /// Signed by us, but not as this app: another id, or macOS would take it for a stranger.
    NotTheSame,
    NotNewer,
    NeedsMacOS(String),
    /// It was started once to the side, and nothing sensible came.
    DoesNotRun,
    /// The library couldn't be copied before a local build gets to it.
    NoCopy(String),
    /// There is no release here, and none could be loaded.
    NoRelease,
    /// macOS kept the two from changing places.
    Refused(String),
}

impl Failure {
    /// Whether loading it in a browser and dragging it to Applications would get further. Never for a file that isn't ours.
    pub fn is_fine_by_hand(&self) -> bool {
        !matches!(self, Self::NotOurs | Self::NotNewer | Self::NeedsMacOS(_) | Self::DoesNotRun)
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BrokeOff => f.write_str("The connection broke off."),
            Self::Server(code) => write!(f, "GitHub answered {code} instead of sending the file."),
            Self::NotLoaded(reason) => write!(f, "It couldn’t be loaded: {}.", plain(reason)),
            Self::NoRoom(bytes) => write!(f, "It needs {} MB of free space for a moment, and there is less.", bytes.div_ceil(1_000_000)),
            Self::NotOurs => f.write_str("The file isn’t signed by Freshcoat’s maker, so it was thrown away."),
            Self::NotTheSame => f.write_str("The file isn’t the Freshcoat you have, so it was thrown away."),
            Self::NotNewer => f.write_str("The file holds an older version, so it was thrown away."),
            Self::NeedsMacOS(version) => write!(f, "It needs macOS {version} or newer."),
            Self::DoesNotRun => f.write_str("It doesn’t run on this Mac, so it was thrown away."),
            Self::NoCopy(reason) => write!(f, "Your library couldn’t be copied first: {}.", plain(reason)),
            Self::NoRelease => f.write_str("There is no release on this Mac, and GitHub can’t be asked right now."),
            Self::Refused(reason) => write!(f, "macOS didn’t let Freshcoat change places with it: {}.", plain(reason)),
        }
    }
}

/// A reason of the system without its number, as part of a sentence.
fn plain(reason: &str) -> &str {
    reason.split(" (os error").next().unwrap_or(reason).trim_end_matches('.')
}

impl std::error::Error for Failure {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// 0 to 1
    Loading(f64),
    Checking,
}

/// Proven in every way, lying beside the app.
pub struct Ready {
    pub(crate) copy: ThisCopy,
    pub(crate) stage: Stage,
    pub(crate) app: PathBuf,
    pub(crate) to: Build,
}

impl Ready {
    pub fn build(&self) -> &Build {
        &self.to
    }
}

/// Loads and proves it. Dropped on the way, nothing of it stays.
pub async fn prepare(copy: ThisCopy, release: Release, tell: impl Fn(Step)) -> Result<Ready, Failure> {
    tell(Step::Loading(0.0));
    let stage = Stage::beside(&copy.app).map_err(|error| Failure::Refused(error.to_string()))?;
    // The file, what is in it, and air to breathe.
    let needed = release.size * 4 + (64 << 20);
    let has_less = |stage: &Stage, bytes| stage.room().is_some_and(|room| room < bytes);
    if has_less(&stage, needed) {
        return Err(Failure::NoRoom(needed));
    }
    let (file, signature) = (stage.file("new.zip"), stage.file("new.zip.minisig"));
    // Somebody else may fill the disk meanwhile.
    let explain = move |failure: Failure, stage: &Stage| if has_less(stage, 16 << 20) { Failure::NoRoom(needed) } else { failure };
    load(&release, &file, &signature, |part| tell(Step::Loading(part))).await.map_err(|failure| explain(failure, &stage))?;
    tell(Step::Checking);
    let work = offload(move || {
        let proven = prove(&copy, release.version, &file, &signature, &stage.unpacked());
        proven.map_err(|failure| explain(failure, &stage)).map(|app| Ready { copy, stage, app, to: release.version.into() })
    });
    work.await.unwrap_or(Err(Failure::DoesNotRun))
}

/// Blocks. The signature comes first: nothing looks into the file before it is known whose it is.
pub(crate) fn prove(copy: &ThisCopy, version: Version, file: &Path, signature: &Path, unpacked: &Path) -> Result<PathBuf, Failure> {
    is_signed(copy.source.key, file, signature)?;
    let app = unpack(file, unpacked)?;
    let about = is_the_same(copy, &app)?;
    // From a local build the way back to the releases may lead to an older version, which somebody asked for.
    let is_newer = copy.local.is_some() || (about.version > copy.version && about.build > copy.version.build());
    if about.version != version || !is_newer {
        return Err(Failure::NotNewer);
    }
    if about.local.is_some() {
        return Err(Failure::NotTheSame);
    }
    is_well(&app, about).map(|()| app)
}

/// A version from the shelf. It was proven when it was put there, and is again: the shelf is a folder anybody can write into.
pub(crate) fn prove_kept(copy: &ThisCopy, build: &Build, file: &Path, unpacked: &Path) -> Result<PathBuf, Failure> {
    let app = unpack(file, unpacked)?;
    let about = is_the_same(copy, &app)?;
    if about.which() != *build {
        return Err(Failure::NotTheSame);
    }
    is_well(&app, about).map(|()| app)
}

/// Whole as it was sealed, by the same certificate, and the same app.
pub(crate) fn is_the_same(copy: &ThisCopy, app: &Path) -> Result<About, Failure> {
    copy.signer.check(app).map_err(|_| Failure::NotTheSame)?;
    About::of(app).filter(|about| about.id == copy.id).ok_or(Failure::NotTheSame)
}

fn is_well(app: &Path, about: About) -> Result<(), Failure> {
    if let Some(needed) = about.needs_macos.filter(|needed| !has_macos(needed)) {
        return Err(Failure::NeedsMacOS(needed));
    }
    runs(&app.join("Contents/MacOS").join(about.program), about.version).then_some(()).ok_or(Failure::DoesNotRun)
}

fn is_signed(key: &str, file: &Path, signature: &Path) -> Result<(), Failure> {
    let check = || {
        let key = PublicKey::from_base64(key).ok()?;
        let signature = Signature::from_file(signature).ok()?;
        let mut sum = key.verify_stream(&signature).ok()?;
        let (mut file, mut part) = (fs::File::open(file).ok()?, vec![0; 1 << 20]);
        loop {
            match file.read(&mut part).ok()? {
                0 => return sum.finalize().ok(),
                count => sum.update(&part[..count]),
            }
        }
    };
    check().ok_or(Failure::NotOurs)
}

/// The one app in the file.
fn unpack(file: &Path, to: &Path) -> Result<PathBuf, Failure> {
    let unpacked = Command::new("/usr/bin/ditto").args(["-x", "-k"]).args([file, to]).stdin(Stdio::null()).output();
    let unpacked = unpacked.map_err(|error| Failure::NotLoaded(error.to_string()))?;
    if !unpacked.status.success() {
        return Err(Failure::NotLoaded("it couldn’t be unpacked".into()));
    }
    let mut found = fs::read_dir(to).into_iter().flatten().flatten().collect::<Vec<_>>();
    let is_app = |entry: &fs::DirEntry| {
        entry.path().extension().is_some_and(|ending| ending == "app") && entry.file_type().is_ok_and(|kind| kind.is_dir())
    };
    match found.pop() {
        Some(only) if found.is_empty() && is_app(&only) => Ok(only.path()),
        _ => Err(Failure::NotTheSame),
    }
}

fn has_macos(needed: &str) -> bool {
    let mut parts = needed.split('.').map(|part| part.parse().ok());
    let mut part = || parts.next().unwrap_or(Some(0));
    let (Some(major), Some(minor), Some(patch)) = (part(), part(), part()) else { return false };
    let needed = NSOperatingSystemVersion { majorVersion: major, minorVersion: minor, patchVersion: patch };
    NSProcessInfo::processInfo().isOperatingSystemAtLeastVersion(needed)
}

/// Long enough for macOS to look through a program it has never seen.
const TRIES: Duration = Duration::from_secs(40);

/// Starts it once to the side, only to say who it is. It opens no window and no library for that.
fn runs(program: &Path, version: Version) -> bool {
    let start = Command::new(program).arg(WELL).env_clear().stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let Ok(mut trial) = start else { return false };
    let begin = Instant::now();
    let ended = loop {
        match trial.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) if begin.elapsed() < TRIES => sleep(Duration::from_millis(20)),
            _ => {
                trial.kill().ok();
                trial.wait().ok();
                break false;
            }
        }
    };
    let mut said = String::new();
    let heard = trial.stdout.take().is_some_and(|out| out.take(1 << 10).read_to_string(&mut said).is_ok());
    ended && heard && said.trim() == well(version)
}

/// The answer to `WELL`.
pub(crate) fn well(version: Version) -> String {
    format!("Freshcoat {version}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_is_a_sentence() {
        let refused = std::io::Error::from_raw_os_error(libc::EACCES).to_string();
        assert_eq!(Failure::Refused(refused).to_string(), "macOS didn’t let Freshcoat change places with it: Permission denied.");
        assert_eq!(Failure::NoRoom(157_300_000).to_string(), "It needs 158 MB of free space for a moment, and there is less.");
        assert!(Failure::BrokeOff.is_fine_by_hand() && !Failure::NotOurs.is_fine_by_hand());
    }
}

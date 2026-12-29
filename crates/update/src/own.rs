//! What this copy of Freshcoat is, and whether it may replace itself.

use std::{
    ffi::CString,
    fmt,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use freshcoat_desktop::{RealMac, is_visiting};
use objc2_foundation::{NSBundle, NSDictionary, NSString, NSURL};
use serde::{Deserialize, Serialize};

use crate::{release::Version, signature::Signer, source::Source};

/// Freshcoat as it is given away. A copy of your own has another id.
const OFFICIAL: &str = "dev.gavg.freshcoat";

/// Somebody built it on this Mac: `scripts/local.sh`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Local {
    /// "main · e3b7fba"
    pub name: String,
    /// When, as `2026-12-29T18:12:04Z`. No two builds share it.
    pub built: String,
}

/// Which Freshcoat it is. Local builds have the version they came from, so that alone doesn't tell them apart.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Build {
    pub version: Version,
    /// None for a release.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local: Option<Local>,
}

impl From<Version> for Build {
    fn from(version: Version) -> Self {
        Self { version, local: None }
    }
}

impl fmt::Display for Build {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.local {
            Some(local) => f.write_str(&local.name),
            None => write!(f, "{}", self.version),
        }
    }
}

/// This copy, which may change places with a newer one.
#[derive(Clone, Debug)]
pub struct ThisCopy {
    pub version: Version,
    pub local: Option<Local>,
    pub(crate) app: PathBuf,
    pub(crate) id: String,
    pub(crate) signer: Signer,
    pub(crate) source: Source,
}

/// Why a copy leaves itself alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhyNot {
    /// Somebody built it, so what is given away isn't the same.
    OwnBuild,
    /// It runs from the disk image.
    Visiting,
    /// It isn't in Applications.
    Elsewhere,
    /// Another user put it there.
    Locked,
    /// It was built here to be tried out. The way to a newer version is the way back to the releases.
    Local,
}

#[derive(Clone, Copy)]
struct Facts<'a> {
    is_official: bool,
    /// Signed with the certificate of the releases, so the next one is the same app to macOS.
    is_ours: bool,
    is_visiting: bool,
    app: &'a Path,
    home: Option<&'a Path>,
    is_writable: bool,
}

impl Facts<'_> {
    fn allow(self) -> Result<(), WhyNot> {
        let is_in = |folder: &Path| self.app.starts_with(folder.join("Applications"));
        match self {
            _ if !self.is_official => Err(WhyNot::OwnBuild),
            _ if self.is_visiting => Err(WhyNot::Visiting),
            _ if !self.is_ours => Err(WhyNot::OwnBuild),
            _ if !is_in(Path::new("/")) && !self.home.is_some_and(is_in) => Err(WhyNot::Elsewhere),
            _ if !self.is_writable => Err(WhyNot::Locked),
            _ => Ok(()),
        }
    }
}

pub fn this_copy() -> Result<ThisCopy, WhyNot> {
    let source = Source::of_this_build().ok_or(WhyNot::OwnBuild)?;
    let app = own_app();
    let about = About::of(&app).ok_or(WhyNot::OwnBuild)?;
    let signer = Signer::mine();
    let home = std::env::home_dir();
    let facts = Facts {
        is_official: RealMac::claim().is_some() && about.id == OFFICIAL,
        is_ours: signer.as_ref().is_some_and(|signer| signer.is_by(source.certificate)),
        is_visiting: is_visiting(),
        app: &app,
        home: home.as_deref(),
        is_writable: may_write(&app) && app.parent().is_some_and(may_write),
    };
    if source.is_rehearsal {
        // It lies in target/ and has an id of its own.
        let facts = Facts { is_official: about.id != OFFICIAL, app: Path::new("/Applications/Try.app"), ..facts };
        facts.allow()?;
    } else {
        facts.allow()?;
    }
    Ok(ThisCopy { version: about.version, local: about.local, id: about.id, signer: signer.ok_or(WhyNot::OwnBuild)?, app, source })
}

impl ThisCopy {
    /// The one that is installed, seen from outside: for `scripts/local.sh`.
    pub fn installed(app: &Path) -> Result<Self, WhyNot> {
        let source = Source::of_this_build().ok_or(WhyNot::OwnBuild)?;
        let app = app.canonicalize().map_err(|_| WhyNot::Elsewhere)?;
        let about = About::of(&app).ok_or(WhyNot::OwnBuild)?;
        let signer = Signer::of(&app).filter(|signer| signer.is_by(source.certificate)).ok_or(WhyNot::OwnBuild)?;
        if !may_write(&app) || !app.parent().is_some_and(may_write) {
            return Err(WhyNot::Locked);
        }
        Ok(Self { version: about.version, local: about.local, id: about.id, signer, app, source })
    }

    pub fn build(&self) -> Build {
        Build { version: self.version, local: self.local.clone() }
    }
}

pub(crate) fn own_app() -> PathBuf {
    let app = PathBuf::from(NSBundle::mainBundle().bundlePath().to_string());
    app.canonicalize().unwrap_or(app)
}

/// The version of the app this runs in, or of the source while there is none around it.
pub fn own_version() -> Version {
    own_build().version
}

/// The same with what tells local builds apart. Read once, by `came_up` when Freshcoat starts: after changing places another
/// one lies where this one came from, and this one still has to know who it is while it ends.
pub fn own_build() -> Build {
    static OWN: OnceLock<Build> = OnceLock::new();
    let source = || Version::read(env!("CARGO_PKG_VERSION")).unwrap_or(Version(0, 0, 0)).into();
    OWN.get_or_init(|| About::of(&own_app()).map_or_else(source, |about| about.which())).clone()
}

/// What an app says about itself.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct About {
    pub id: String,
    pub version: Version,
    pub build: u64,
    pub program: String,
    pub needs_macos: Option<String>,
    pub local: Option<Local>,
}

impl About {
    pub fn of(app: &Path) -> Option<Self> {
        let info = NSURL::from_file_path(app.join("Contents/Info.plist"))?;
        // SAFETY: it is only asked for texts, each of which is checked.
        let info = unsafe { NSDictionary::<NSString>::dictionaryWithContentsOfURL_error(&info) }.ok()?;
        let text = |key: &str| {
            let value = info.objectForKey(&NSString::from_str(key))?;
            value.downcast::<NSString>().ok().map(|text| text.to_string())
        };
        Some(Self {
            id: text("CFBundleIdentifier")?,
            version: Version::read(&text("CFBundleShortVersionString")?)?,
            build: text("CFBundleVersion")?.parse().ok()?,
            program: text("CFBundleExecutable").filter(|name| !name.contains('/'))?,
            needs_macos: text("LSMinimumSystemVersion"),
            local: text("FreshcoatLocal").zip(text("FreshcoatBuilt")).map(|(name, built)| Local { name, built }),
        })
    }

    pub fn which(&self) -> Build {
        Build { version: self.version, local: self.local.clone() }
    }
}

fn may_write(path: &Path) -> bool {
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else { return false };
    // SAFETY: a path that ends in a zero.
    unsafe { libc::access(path.as_ptr(), libc::W_OK) == 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_may_update_itself() {
        let (home, app) = (Path::new("/Users/me"), Path::new("/Applications/Freshcoat.app"));
        let good = Facts { is_official: true, is_ours: true, is_visiting: false, app, home: Some(home), is_writable: true };
        assert_eq!(good.allow(), Ok(()));
        assert_eq!(Facts { app: Path::new("/Users/me/Applications/Freshcoat.app"), ..good }.allow(), Ok(()));
        assert_eq!(Facts { app: Path::new("/Applications/Pictures/Freshcoat.app"), ..good }.allow(), Ok(()));

        assert_eq!(Facts { is_official: false, ..good }.allow(), Err(WhyNot::OwnBuild), "FRESHCOAT_ID");
        assert_eq!(
            Facts { is_ours: false, ..good }.allow(),
            Err(WhyNot::OwnBuild),
            "built from the source, and signed by somebody else or by nobody"
        );
        assert_eq!(Facts { is_visiting: true, ..good }.allow(), Err(WhyNot::Visiting));
        for elsewhere in ["/Users/me/Downloads/Freshcoat.app", "/Users/you/Applications/Freshcoat.app", "/ApplicationsToo/Freshcoat.app"] {
            assert_eq!(Facts { app: Path::new(elsewhere), ..good }.allow(), Err(WhyNot::Elsewhere), "{elsewhere}");
        }
        assert_eq!(Facts { home: None, ..good }.allow(), Ok(()));
        assert_eq!(Facts { is_writable: false, ..good }.allow(), Err(WhyNot::Locked));
    }

    #[test]
    fn a_test_never_updates_anything() {
        assert_eq!(this_copy().err(), Some(WhyNot::OwnBuild));
        assert_eq!(own_version().to_string(), env!("CARGO_PKG_VERSION"));
    }
}

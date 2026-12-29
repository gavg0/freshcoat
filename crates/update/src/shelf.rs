//! Versions of Freshcoat that wait on this Mac: the last release that was here, and local builds. They are packed, because
//! macOS would find the wallpaper extension in every app that lies around.

use std::{
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use freshcoat_desktop::offload;
use serde::{Deserialize, Serialize};

use crate::{
    copies::beside,
    load::latest,
    own::{Build, ThisCopy},
    proof::{Failure, Ready, Step, is_the_same, prepare, prove_kept},
    stage::Stage,
};

/// So many local builds are kept.
const MOST: usize = 5;

/// One version on the shelf.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    #[serde(flatten)]
    pub build: Build,
    /// Both of its files begin like this. Never read from them.
    #[serde(skip)]
    name: String,
}

impl Kept {
    pub fn made_up(build: Build) -> Self {
        Self { name: name_of(&build), build }
    }

    /// What tells it apart from the others.
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// What somebody wants to run.
#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    /// The newest release.
    Stable,
    Local(Kept),
}

pub struct Shelf(PathBuf);

impl Shelf {
    /// `Freshcoat Versions` beside the library `Freshcoat`.
    pub fn of(library: &Path) -> Self {
        Self(beside(library, "Versions"))
    }

    /// The release first, then local builds, the newest first.
    pub fn all(&self) -> Vec<Kept> {
        let read = |entry: fs::DirEntry| {
            let path = entry.path();
            let name = path.file_name()?.to_str()?.strip_suffix(".json")?.to_owned();
            let kept: Kept = serde_json::from_slice(&fs::read(&path).ok()?).ok()?;
            self.0.join(format!("{name}.zip")).is_file().then_some(Kept { name, ..kept })
        };
        let mut all: Vec<_> = fs::read_dir(&self.0).into_iter().flatten().flatten().filter_map(read).collect();
        all.sort_by(|a, b| {
            let built = |kept: &Kept| kept.build.local.as_ref().map(|local| local.built.clone());
            let releases_first = a.build.local.is_some().cmp(&b.build.local.is_some());
            releases_first.then_with(|| built(b).cmp(&built(a))).then_with(|| b.build.version.cmp(&a.build.version))
        });
        all
    }

    /// Packs an app and keeps it. Only one that is the same app as `copy` to macOS.
    pub fn put(&self, app: &Path, copy: &ThisCopy) -> Result<Kept, Failure> {
        let kept = Kept::made_up(is_the_same(copy, app)?.which());
        if self.all().contains(&kept) {
            return Ok(kept);
        }
        self.pack(app, &kept).map_err(|error| Failure::Refused(error.to_string()))?;
        let is_release = kept.build.local.is_none();
        let (releases, locals): (Vec<_>, Vec<_>) = self.all().into_iter().partition(|kept| kept.build.local.is_none());
        let old = if is_release { releases.into_iter().skip(1) } else { locals.into_iter().skip(MOST) };
        old.filter(|old| *old != kept).for_each(|old| self.remove(&old));
        Ok(kept)
    }

    fn pack(&self, app: &Path, kept: &Kept) -> io::Result<()> {
        fs::create_dir_all(&self.0)?;
        let draft = self.0.join(".draft.zip");
        fs::remove_file(&draft).ok();
        let packed = Command::new("/usr/bin/ditto")
            .args(["-c", "-k", "--keepParent", "--norsrc", "--noextattr", "--noacl"])
            .args([app, &draft])
            .stdin(Stdio::null())
            .output()?;
        if !packed.status.success() {
            fs::remove_file(&draft).ok();
            return Err(io::Error::other("it couldn’t be packed"));
        }
        fs::rename(draft, self.file(kept))?;
        // Last: what has no such file isn't on the shelf.
        fs::write(self.0.join(format!("{}.json", kept.name)), serde_json::to_vec_pretty(kept)?)
    }

    pub fn remove(&self, kept: &Kept) {
        fs::remove_file(self.0.join(format!("{}.json", kept.name))).ok();
        fs::remove_file(self.file(kept)).ok();
    }

    fn file(&self, kept: &Kept) -> PathBuf {
        self.0.join(format!("{}.zip", kept.name))
    }

    /// Unpacks it beside the installed app and proves it again. Blocks.
    pub(crate) fn take(&self, kept: &Kept, copy: ThisCopy) -> Result<Ready, Failure> {
        let stage = Stage::beside(&copy.app).map_err(|error| Failure::Refused(error.to_string()))?;
        self.take_to(stage, kept, copy)
    }

    pub(crate) fn take_to(&self, stage: Stage, kept: &Kept, copy: ThisCopy) -> Result<Ready, Failure> {
        let app = prove_kept(&copy, &kept.build, &self.file(kept), &stage.unpacked())?;
        Ok(Ready { copy, stage, app, to: kept.build.clone() })
    }
}

/// "0.5.0", or "20261229181204-main-e3b7fba"
fn name_of(build: &Build) -> String {
    let Some(local) = &build.local else { return build.version.to_string() };
    let built: String = local.built.chars().filter(char::is_ascii_digit).collect();
    let words = local.name.split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| !word.is_empty());
    words.fold(built, |name, word| format!("{name}-{word}")).chars().take(80).collect()
}

/// Gets what was chosen ready. For the releases GitHub is asked first, and what lies here has to do when it has nothing newer or
/// doesn't answer.
pub async fn switch_to(choice: Choice, copy: ThisCopy, library: &Path, tell: impl Fn(Step)) -> Result<Ready, Failure> {
    let shelf = Shelf::of(library);
    let kept = match choice {
        Choice::Local(kept) => kept,
        Choice::Stable => {
            let here = shelf.all().into_iter().find(|kept| kept.build.local.is_none());
            match (latest().await, here) {
                (Ok(release), here) if here.as_ref().is_none_or(|here| release.version > here.build.version) => {
                    return prepare(copy, release, tell).await;
                }
                (_, Some(here)) => here,
                _ => return Err(Failure::NoRelease),
            }
        }
    };
    tell(Step::Checking);
    offload(move || shelf.take(&kept, copy)).await.unwrap_or(Err(Failure::DoesNotRun))
}

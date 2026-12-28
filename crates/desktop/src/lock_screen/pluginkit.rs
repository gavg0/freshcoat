//! Makes the extension in this copy of Freshcoat the one macOS starts, with macOS's own `pluginkit`.

use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use super::{PROVIDER, refusal::LockScreenRefusal};

const TOOL: &str = "/usr/bin/pluginkit";
const REGISTER: &str = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";

type Run<'a> = &'a dyn Fn(&str, &[&str]) -> Option<String>;

/// What somebody decided about an extension. macOS may leave one that isn't its own switched off until it is `Use`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Election {
    None,
    Use,
    Ignore,
    /// Another copy counts instead of this one.
    Outdone,
}

#[derive(Clone, Debug, PartialEq)]
struct Copy {
    path: PathBuf,
    /// None where macOS doesn't say, as for its own wallpapers.
    version: Option<String>,
    election: Election,
}

struct Known {
    /// None while macOS doesn't know this copy.
    election: Option<Election>,
    /// macOS starts this copy, whatever others there are.
    is_first: bool,
    /// The one macOS starts instead comes first.
    others: Vec<PathBuf>,
}

pub(super) struct PluginKit<'a> {
    pub app: &'a Path,
    pub extension: &'a Path,
    pub version: &'a str,
    pub run: Run<'a>,
    pub pause: &'a dyn Fn(Duration),
}

impl PluginKit<'_> {
    pub fn register(&self, afresh: bool) -> Result<(), LockScreenRefusal> {
        let mut known = self.known();
        if known.is_first && known.election == Some(Election::Use) && known.others.is_empty() && !afresh {
            return Ok(());
        }
        let path = self.extension.to_string_lossy();
        for turn in 0..3 {
            // One in an old copy of Freshcoat or in its disk image could be started instead of this one. The image that is still
            // open comes back by itself, so it only has to be behind this one: of one version the last to be added counts.
            for other in &known.others {
                self.tool(&["-r", &other.to_string_lossy()]);
            }
            if turn == 2 {
                (self.run)(REGISTER, &["-f", "-R", &self.app.to_string_lossy()]);
            }
            self.tool(&["-a", &path]);
            for _ in 0..5 {
                known = self.known();
                if known.election == Some(Election::None) {
                    self.tool(&["-e", "use", "-i", PROVIDER]);
                    known = self.known();
                }
                // Nobody but the user switches it off, so it isn't switched on again behind their back.
                if known.election == Some(Election::Ignore) {
                    return Err(LockScreenRefusal::SwitchedOff);
                }
                if known.is_first {
                    return Ok(());
                }
                (self.pause)(Duration::from_millis(400));
            }
        }
        Err(match known.others.first() {
            Some(other) => LockScreenRefusal::OtherCopy(app_around(other)),
            None => "macOS didn't take Freshcoat as a wallpaper.".into(),
        })
    }

    fn known(&self) -> Known {
        let copies = listed(self.run);
        let ours = copies.iter().find(|copy| self.is_ours(copy));
        // Without `-D` it names the one copy macOS would take.
        let first = self.tool(&["-m", "-v", "-i", PROVIDER]).and_then(|said| read_list(&said).into_iter().next());
        let mut others: Vec<PathBuf> = copies.iter().filter(|copy| copy.path != self.extension).map(|copy| copy.path.clone()).collect();
        if let Some(first) = &first {
            others.sort_by_key(|other| *other != first.path);
        }
        let is_first = match &first {
            Some(first) => self.is_ours(first) && first.election != Election::Outdone,
            None => ours.is_some_and(|ours| ours.election != Election::Outdone) && others.is_empty(),
        };
        Known { election: ours.map(|copy| copy.election), is_first, others }
    }

    fn is_ours(&self, copy: &Copy) -> bool {
        copy.path == self.extension && copy.version.as_deref().is_none_or(|version| version == self.version)
    }

    fn tool(&self, arguments: &[&str]) -> Option<String> {
        (self.run)(TOOL, arguments)
    }
}

/// The app an extension is in, which is what people know.
fn app_around(extension: &Path) -> PathBuf {
    extension.ancestors().find(|part| part.extension().is_some_and(|ending| ending == "app")).unwrap_or(extension).to_owned()
}

/// The copies of the extension macOS knows. `-D` names all of them, whatever their version is.
fn listed(run: Run) -> Vec<Copy> {
    run(TOOL, &["-m", "-D", "-v", "-i", PROVIDER]).map(|said| read_list(&said)).unwrap_or_default()
}

/// Lines like `+    dev.gavg.freshcoat.live(0.3.0)<tab>UUID<tab>date<tab>path`, with `((null))` for a version it doesn't know.
fn read_list(said: &str) -> Vec<Copy> {
    let read = |line: &str| {
        let (name, rest) = line.split_once('\t')?;
        let (id, version) = name.trim_start_matches(|c: char| !c.is_alphanumeric()).split_once('(')?;
        let path = rest.rsplit('\t').next().filter(|path| path.starts_with('/'))?;
        let version = version.trim_end().strip_suffix(')').filter(|version| *version != "(null)").map(str::to_owned);
        let election = match name.trim_start().chars().next() {
            Some('+' | '!') => Election::Use,
            Some('-') => Election::Ignore,
            Some('=') => Election::Outdone,
            _ => Election::None,
        };
        (id == PROVIDER).then(|| Copy { path: path.trim_end().into(), version, election })
    };
    said.lines().filter_map(read).collect()
}

/// The same for a person to read.
pub(super) fn copies_known(run: Run) -> Vec<String> {
    let copies = listed(run);
    if copies.is_empty() {
        return vec![format!("macOS doesn't know {PROVIDER}")];
    }
    let line = |copy: Copy| {
        let election = match copy.election {
            Election::Use => "switched on",
            Election::Ignore => "switched off",
            Election::None => "nobody switched it on or off",
            Election::Outdone => "another copy counts",
        };
        let version = copy.version.as_deref().unwrap_or("without a version");
        format!("macOS knows {PROVIDER} {version} ({election}): {}", copy.path.display())
    };
    copies.into_iter().map(line).collect()
}

/// What a tool of macOS says. None when it fails or takes longer than anybody waits.
pub(super) fn run(tool: &str, arguments: &[&str]) -> Option<String> {
    let started = Command::new(tool).args(arguments).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let mut child = started.ok()?;
    let mut out = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut said = String::new();
        out.read_to_string(&mut said).ok();
        said
    });
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        match child.try_wait().ok()? {
            Some(status) => return reader.join().ok().filter(|_| status.success()),
            None if Instant::now() >= end => {
                child.kill().ok();
                child.wait().ok();
                return None;
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

#[cfg(test)]
#[path = "../tests/lock_screen_pluginkit.rs"]
mod tests;

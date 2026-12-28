//! Makes Freshcoat the wallpaper macOS has chosen. Blocks, on a thread of its own.

use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use freshcoat_kit::{WallpaperFolder, folder::write_atomic};

use super::{
    PROVIDER,
    agent::Agent,
    is_drawing,
    log::Log,
    refusal::LockScreenRefusal,
    store::{Store, Wish},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Ending {
    /// And whether the agent was ended for it.
    Chosen(bool),
    /// Nobody wants it any more, or another wallpaper was picked meanwhile. Nothing was written.
    Stopped,
    Refused(LockScreenRefusal),
}

/// A Space of a display that becomes Freshcoat's.
pub(crate) struct Place {
    /// None where macOS names no Space.
    pub space: Option<String>,
    pub display: String,
    /// In seconds since 1970. What was set here later than that was picked by somebody.
    pub since: f64,
}

pub(crate) struct Choose {
    pub agent: Arc<dyn Agent>,
    pub log: Arc<Log>,
    pub folder: WallpaperFolder,
    pub wish: Wish,
    pub places: Vec<Place>,
    /// The agent is ended even when everything is chosen already.
    pub ends_anyway: bool,
    pub extension_too: bool,
    /// The extension may be another one than macOS knows.
    pub is_fresh: bool,
    pub stop: Arc<AtomicBool>,
}

impl Choose {
    const TRIES: usize = 3;
    /// The second one only when macOS didn't keep the choice.
    const ENDS: usize = 2;

    pub fn run(self) -> Ending {
        if let Err(reason) = self.agent.register(self.is_fresh) {
            self.log.say(format!("not chosen: {reason}"));
            return Ending::Refused(reason);
        }
        self.log.say("macOS has the extension");
        for turn in 0..Self::ENDS {
            if turn > 0 && (self.stop.load(Ordering::Acquire) || self.is_there()) {
                return Ending::Chosen(true);
            }
            match self.write(turn == 0) {
                Ok(Some(true)) => (),
                Ok(Some(false)) if turn == 0 && !self.ends_anyway => return Ending::Chosen(false),
                Ok(Some(false)) => (),
                Ok(None) if turn == 0 => return Ending::Stopped,
                Ok(None) => return Ending::Chosen(true),
                Err(reason) => {
                    self.log.say(format!("not chosen: {reason}"));
                    return Ending::Refused(reason);
                }
            }
            self.agent.end(self.extension_too && turn == 0);
            self.log.say("WallpaperAgent was ended so it reads the choice");
            self.agent.pause(Duration::from_millis(1500));
        }
        if self.is_there() {
            return Ending::Chosen(true);
        }
        let reason = "macOS put another wallpaper back each time Freshcoat was chosen.";
        self.log.say(format!("not chosen: {reason}"));
        Ending::Refused(reason.into())
    }

    /// Whether macOS kept the choice where it can be seen. It may have cleaned up other records.
    fn is_there(&self) -> bool {
        let store = self.agent.read_store().ok().and_then(|bytes| Store::read(&bytes));
        store.is_some_and(|store| self.places.iter().all(|place| store.is_ours(place.space.as_deref(), &place.display)))
    }

    /// Whether somebody picked another wallpaper since this began: macOS can take many seconds to register an extension.
    fn is_overtaken(&self, store: &Store) -> bool {
        self.places.iter().any(|Place { space, display, since }| {
            let chosen = store.chosen(space.as_deref(), display);
            let other = chosen.filter(|chosen| chosen.provider != PROVIDER && chosen.at > since + 1.0);
            other.is_some_and(|other| !other.file.is_some_and(|file| is_drawing(&self.folder, &file)))
        })
    }

    /// True when it wrote, false when there was nothing to write, None when it was stopped.
    fn write(&self, is_first: bool) -> Result<Option<bool>, LockScreenRefusal> {
        for _ in 0..Self::TRIES {
            let bytes = self.read()?;
            let store = Store::read(&bytes).ok_or_else(|| self.odd("not a store"))?;
            if is_first && self.is_overtaken(&store) {
                self.log.say("not chosen: another wallpaper was picked meanwhile");
                return Ok(None);
            }
            let next = store.choose(&self.wish).map_err(|what| self.odd(what))?;
            if self.stop.load(Ordering::Acquire) {
                return Ok(None);
            }
            let Some(next) = next else { return Ok(Some(false)) };
            let next = next.bytes().ok_or_else(|| self.odd("can't be written back"))?;
            // Later ones are full of Freshcoat's own drawings, which it sets before it is chosen.
            let before = self.folder.root.join("live/macos-before.plist");
            if !store.has_ours() && !before.exists() {
                write_atomic(&before, &bytes)
                    .map_err(|error| self.failed("Freshcoat couldn't keep a copy of macOS's wallpaper settings", &error))?;
            }
            if self.stop.load(Ordering::Acquire) {
                return Ok(None);
            }
            let written = self.agent.write_store(&bytes, &next);
            // The agent writes it whenever it likes.
            if !written.map_err(|error| self.failed("macOS's wallpaper settings couldn't be written", &error))? {
                self.agent.pause(Duration::from_millis(300));
                continue;
            }
            self.log.say(format!(
                "chosen for {} of {} displays",
                self.wish.displays.len(),
                self.wish.displays.len() + self.wish.others.len()
            ));
            return Ok(Some(true));
        }
        Err("macOS kept changing its wallpaper settings.".into())
    }

    fn read(&self) -> Result<Vec<u8>, LockScreenRefusal> {
        self.agent.read_store().map_err(|error| self.failed("macOS's wallpaper settings couldn't be read", &error))
    }

    fn failed(&self, what: &str, error: &io::Error) -> LockScreenRefusal {
        self.log.say(format!("{what}: {error}"));
        LockScreenRefusal::of(what, error)
    }

    fn odd(&self, what: &str) -> LockScreenRefusal {
        self.log.say(format!("the store isn't as expected: {what}"));
        "This macOS keeps its wallpaper settings in a way Freshcoat doesn't know.".into()
    }
}

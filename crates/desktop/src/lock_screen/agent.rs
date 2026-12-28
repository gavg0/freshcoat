//! Everything macOS that handing over the lock screen needs, behind one trait, so all of its rules can be tested without a Mac.

use std::{any::Any, io, rc::Rc, time::Duration};

use super::refusal::LockScreenRefusal;
use crate::Rest;
pub(crate) use crate::spaces::Desktops;

/// When the store was last written. Another one: it may say something else.
pub(crate) type Mark = (i64, i64, u64);

/// The ones that say they block are called from a thread of their own, all others on the main thread.
pub(crate) trait Agent: Send + Sync {
    /// Whether this copy of Freshcoat has the extension and is where macOS runs it from.
    fn is_installed(&self) -> bool;
    /// The extension's in this copy, another one for each build. Empty without one.
    fn version(&self) -> String;
    /// Makes this copy's extension the one macOS starts. `afresh` also when it seems to know it: it can be another build of the
    /// same version. Blocks.
    fn register(&self, afresh: bool) -> Result<(), LockScreenRefusal>;

    fn store_mark(&self) -> Option<Mark>;
    fn read_store(&self) -> io::Result<Vec<u8>>;
    /// False, and nothing is written, when it isn't `before` any more.
    fn write_store(&self, before: &[u8], bytes: &[u8]) -> io::Result<bool>;
    /// Ends WallpaperAgent, which macOS starts again at once. Blocks until it is gone.
    fn end(&self, extension_too: bool);
    fn pause(&self, wait: Duration);

    /// The extension's process.
    fn process(&self) -> Option<i32>;
    /// What the extension said last. It can be from a process that is gone.
    fn report(&self) -> u64;
    /// Tells the extension that there is a new scene.
    fn post(&self);

    /// Displays on, and this login session in front.
    fn is_awake(&self) -> bool;
    fn rest(&self) -> Option<Rest>;
    fn is_on_battery(&self) -> bool;
    fn desktops(&self, display: &str) -> Desktops;

    /// In seconds, only forward. Stands still while the Mac sleeps, as alarms do.
    fn now(&self) -> f64;
    /// In seconds since 1970.
    fn date(&self) -> f64;
    /// Rings once unless it is dropped before.
    fn alarm(&self, wait: f64, ring: Rc<dyn Fn()>) -> Box<dyn Any>;
    /// Calls back whenever the extension says something, and when the Mac, its displays or this login session come back.
    fn watch(&self, heard: Rc<dyn Fn()>, woke: Rc<dyn Fn()>) -> Box<dyn Any>;
}

/// In the lab and in development builds: nothing is there, and nothing happens.
pub(crate) struct NoAgent;

impl Agent for NoAgent {
    fn is_installed(&self) -> bool {
        false
    }

    fn version(&self) -> String {
        String::new()
    }

    fn register(&self, _: bool) -> Result<(), LockScreenRefusal> {
        Err("This copy of Freshcoat isn't the installed app.".into())
    }

    fn store_mark(&self) -> Option<Mark> {
        None
    }

    fn read_store(&self) -> io::Result<Vec<u8>> {
        Err(io::ErrorKind::NotFound.into())
    }

    fn write_store(&self, _: &[u8], _: &[u8]) -> io::Result<bool> {
        Err(io::ErrorKind::PermissionDenied.into())
    }

    fn end(&self, _: bool) {}

    fn pause(&self, _: Duration) {}

    fn process(&self) -> Option<i32> {
        None
    }

    fn report(&self) -> u64 {
        0
    }

    fn post(&self) {}

    fn is_awake(&self) -> bool {
        false
    }

    fn rest(&self) -> Option<Rest> {
        None
    }

    fn is_on_battery(&self) -> bool {
        false
    }

    fn desktops(&self, _: &str) -> Desktops {
        Desktops::default()
    }

    fn now(&self) -> f64 {
        0.0
    }

    fn date(&self) -> f64 {
        0.0
    }

    fn alarm(&self, _: f64, _: Rc<dyn Fn()>) -> Box<dyn Any> {
        Box::new(())
    }

    fn watch(&self, _: Rc<dyn Fn()>, _: Rc<dyn Fn()>) -> Box<dyn Any> {
        Box::new(())
    }
}

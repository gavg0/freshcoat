use std::{cell::RefCell, path::Path, ptr::NonNull, rc::Rc, time::Duration};

use block2::RcBlock;
use freshcoat_kit::WallpaperFolder;
use objc2::{
    rc::Retained,
    runtime::{NSObjectProtocol, ProtocolObject},
};
use objc2_app_kit::{
    NSApplicationDidChangeScreenParametersNotification, NSWorkspace, NSWorkspaceActiveSpaceDidChangeNotification,
    NSWorkspaceDidWakeNotification, NSWorkspaceScreensDidWakeNotification, NSWorkspaceSessionDidBecomeActiveNotification,
};
use objc2_foundation::{
    NSNotification, NSNotificationCenter, NSNotificationName, NSOperationQueue, NSSystemClockDidChangeNotification,
    NSSystemTimeZoneDidChangeNotification,
};

use crate::{
    appearance::{MacAppearance, SystemWatch},
    timer::{Delay, FolderWatcher},
    world::DesktopEvent,
};

struct Observer {
    center: Retained<NSNotificationCenter>,
    token: Retained<ProtocolObject<dyn NSObjectProtocol>>,
}

impl Observer {
    fn new(center: &Retained<NSNotificationCenter>, name: &NSNotificationName, heard: impl Fn() + 'static) -> Self {
        let block = RcBlock::new(move |_: NonNull<NSNotification>| heard());
        // SAFETY: on the main queue, so the block stays on the thread it was made on.
        let token =
            unsafe { center.addObserverForName_object_queue_usingBlock(Some(name), None, Some(&NSOperationQueue::mainQueue()), &block) };
        Self { center: center.clone(), token }
    }
}

impl Drop for Observer {
    fn drop(&mut self) {
        // SAFETY: the token is what this center gave us.
        unsafe { self.center.removeObserver((*self.token).as_ref()) };
    }
}

/// Calls back when the Mac, its displays or this login session come back, until this is dropped.
pub(crate) struct Waking(#[expect(dead_code, reason = "held for its drop")] Vec<Observer>);

impl Waking {
    pub fn new(woke: Rc<dyn Fn()>) -> Self {
        let center = NSWorkspace::sharedWorkspace().notificationCenter();
        // SAFETY: constants of AppKit.
        let names = unsafe {
            [NSWorkspaceDidWakeNotification, NSWorkspaceScreensDidWakeNotification, NSWorkspaceSessionDidBecomeActiveNotification]
        };
        let observe = |name| {
            let woke = woke.clone();
            Observer::new(&center, name, move || woke())
        };
        Self(names.into_iter().map(observe).collect())
    }
}

/// The moments the desktop may need another look, reported on the main thread until this is dropped.
pub(crate) struct DesktopEvents {
    _observers: Vec<Observer>,
    _folders: Vec<FolderWatcher>,
    _appearance: SystemWatch,
}

impl DesktopEvents {
    pub fn new(folder: &WallpaperFolder, report: Rc<dyn Fn(DesktopEvent)>) -> Self {
        // SAFETY: constants of AppKit and Foundation.
        let names = unsafe {
            [
                (true, NSWorkspaceActiveSpaceDidChangeNotification, DesktopEvent::Space),
                (true, NSWorkspaceDidWakeNotification, DesktopEvent::Woke),
                (true, NSWorkspaceScreensDidWakeNotification, DesktopEvent::Woke),
                (true, NSWorkspaceSessionDidBecomeActiveNotification, DesktopEvent::Woke),
                (false, NSApplicationDidChangeScreenParametersNotification, DesktopEvent::Displays),
                (false, NSSystemClockDidChangeNotification, DesktopEvent::Clock),
                (false, NSSystemTimeZoneDidChangeNotification, DesktopEvent::Clock),
            ]
        };
        let (workspace, own) = (NSWorkspace::sharedWorkspace().notificationCenter(), NSNotificationCenter::defaultCenter());
        let observe = |(of_workspace, name, event)| {
            let report = report.clone();
            Observer::new(if of_workspace { &workspace } else { &own }, name, move || {
                if event == DesktopEvent::Clock {
                    jiff::tz::reset_system_time_zone_cache();
                }
                report(event);
            })
        };
        let changes = Changes::new(folder, report.clone());
        Self {
            _observers: names.into_iter().map(observe).collect(),
            _folders: Changes::watch(changes, folder),
            _appearance: MacAppearance::watch(move || report(DesktopEvent::Appearance)),
        }
    }
}

/// What changed in the library, a moment later: a save writes several files in a row.
struct Changes {
    state_file: std::path::PathBuf,
    state: RefCell<Option<Vec<u8>>>,
    pending: RefCell<Option<Delay>>,
    report: Rc<dyn Fn(DesktopEvent)>,
}

impl Changes {
    const PAUSE: Duration = Duration::from_millis(200);

    fn new(folder: &WallpaperFolder, report: Rc<dyn Fn(DesktopEvent)>) -> Rc<Self> {
        let state_file = folder.state();
        Rc::new(Self { state: RefCell::new(std::fs::read(&state_file).ok()), state_file, pending: RefCell::default(), report })
    }

    fn watch(this: Rc<Self>, folder: &WallpaperFolder) -> Vec<FolderWatcher> {
        // Photos too: a picture can be there before its photo.
        let (pictures, collections, photos) = (folder.pictures(), folder.collections(), folder.photos());
        let documents: [&Path; 3] = [&pictures, &collections, &photos];
        let (soon, root) = (this.clone(), this);
        vec![
            FolderWatcher::new(&documents, move || Self::changed_soon(&soon)),
            FolderWatcher::new(&[&folder.root], move || {
                if root.has_new_state() {
                    Self::changed_soon(&root);
                }
            }),
        ]
    }

    /// The engine's own status lands in the same folder: only a new state counts.
    fn has_new_state(&self) -> bool {
        let Ok(new) = std::fs::read(&self.state_file) else { return false };
        if self.state.borrow().as_ref() == Some(&new) {
            return false;
        }
        self.state.replace(Some(new));
        true
    }

    fn changed_soon(this: &Rc<Self>) {
        if this.pending.borrow().is_some() {
            return;
        }
        let me = Rc::downgrade(this);
        let delay = Delay::new(Self::PAUSE, move || {
            if let Some(this) = me.upgrade() {
                let done = this.pending.take();
                drop(done);
                (this.report)(DesktopEvent::Changed);
            }
        });
        *this.pending.borrow_mut() = Some(delay);
    }
}

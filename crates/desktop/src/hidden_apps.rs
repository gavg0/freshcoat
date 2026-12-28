//! The other apps, away while a picture is tried on. Which ones is on disk before they go, so they come back after a crash too.

use std::{cell::RefCell, fs, path::PathBuf};

use freshcoat_kit::WallpaperFolder;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSRunningApplication, NSWorkspace};
use serde::{Deserialize, Serialize};

use crate::real::RealMac;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct HiddenApp {
    /// Another app can have it by the next start, so all of this has to fit.
    pid: i32,
    /// In milliseconds since 1970. macOS doesn't know it for every app.
    launched: Option<i64>,
    bundle: Option<String>,
}

impl HiddenApp {
    fn of(app: &NSRunningApplication) -> Self {
        Self {
            pid: app.processIdentifier(),
            launched: app.launchDate().map(|date| (date.timeIntervalSince1970() * 1000.0).round() as i64),
            bundle: app.bundleIdentifier().map(|id| id.to_string()),
        }
    }

    fn unhide(&self) {
        let app = NSRunningApplication::runningApplicationWithProcessIdentifier(self.pid);
        if let Some(app) = app.filter(|app| Self::of(app) == *self) {
            app.unhide();
        }
    }
}

pub struct HiddenApps {
    folder: WallpaperFolder,
    apps: RefCell<Vec<HiddenApp>>,
}

impl HiddenApps {
    /// Shows those again that a Freshcoat left hidden when it crashed.
    pub fn new(_: RealMac, folder: WallpaperFolder) -> Self {
        let hidden = Self::read(folder);
        hidden.bring_back();
        hidden
    }

    fn read(folder: WallpaperFolder) -> Self {
        Self { apps: RefCell::new(folder.read(&Self::file(&folder)).unwrap_or_default()), folder }
    }

    fn file(folder: &WallpaperFolder) -> PathBuf {
        folder.desktop().join("hidden-apps.json")
    }

    /// Hides every app that can be seen, except Freshcoat.
    pub fn hide(&self) {
        let Some(main) = MainThreadMarker::new() else { return };
        let own = NSRunningApplication::currentApplication().processIdentifier();
        let is_seen = |app: &NSRunningApplication| {
            app.activationPolicy() == NSApplicationActivationPolicy::Regular && !app.isHidden() && app.processIdentifier() != own
        };
        let running = NSWorkspace::sharedWorkspace().runningApplications();
        self.remember(running.iter().filter(|app| is_seen(app)).map(|app| HiddenApp::of(&app)).collect());
        NSApplication::sharedApplication(main).hideOtherApplications(None);
    }

    fn remember(&self, apps: Vec<HiddenApp>) {
        // When it can't be written they still come back, only not after a crash.
        self.folder.write(&apps, &Self::file(&self.folder)).ok();
        self.apps.replace(apps);
    }

    /// Shows them again. Does nothing the second time.
    pub fn bring_back(&self) {
        self.give_back(HiddenApp::unhide);
    }

    fn give_back(&self, unhide: impl Fn(&HiddenApp)) {
        self.apps.take().iter().for_each(unhide);
        fs::remove_file(Self::file(&self.folder)).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::scratch;

    fn app(pid: i32) -> HiddenApp {
        HiddenApp { pid, launched: Some(1_798_039_620_123), bundle: Some("com.apple.finder".into()) }
    }

    fn given_back(hidden: &HiddenApps) -> Vec<HiddenApp> {
        let given = RefCell::new(Vec::new());
        hidden.give_back(|app| given.borrow_mut().push(app.clone()));
        given.take()
    }

    #[test]
    fn they_come_back_once_also_after_a_crash() {
        let folder = WallpaperFolder::new(scratch("hidden"));
        let first = HiddenApps::read(folder.clone());
        assert!(given_back(&first).is_empty());
        let apps = vec![app(4), HiddenApp { launched: None, bundle: None, ..app(5) }];
        first.remember(apps.clone());
        // This one died, and the next start finds them.
        let second = HiddenApps::read(folder.clone());
        assert_eq!(given_back(&second), apps);
        assert!(given_back(&second).is_empty());
        assert!(given_back(&HiddenApps::read(folder.clone())).is_empty());
        assert_eq!(given_back(&first), apps);
        fs::remove_dir_all(folder.root).ok();
    }

    #[test]
    fn an_app_is_found_again_by_what_is_kept() {
        for app in NSWorkspace::sharedWorkspace().runningApplications().iter().take(20) {
            let kept = HiddenApp::of(&app);
            if let Some(found) = NSRunningApplication::runningApplicationWithProcessIdentifier(kept.pid) {
                assert!(HiddenApp::of(&found) == kept);
            }
        }
        assert!(app(4) != app(5) && app(4) != HiddenApp { launched: Some(1), ..app(4) });
    }
}

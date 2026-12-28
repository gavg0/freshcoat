//! The windows and apps of this Mac. Nothing in here runs in a test or a lab: it needs the key only the bundled app gets.

use std::{
    any::Any,
    cell::{Cell, RefCell},
    ptr::NonNull,
    rc::Rc,
};

use async_channel::Sender;
use block2::RcBlock;
use freshcoat_desktop::{HiddenApps, RealMac, SystemWatch};
use freshcoat_kit::{DisplayInfo, WallpaperFolder};
use objc2::{
    MainThreadMarker,
    rc::{Retained, Weak},
    runtime::{AnyObject, NSObjectProtocol, ProtocolObject},
};
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSAnimationContext, NSApplication, NSApplicationDidChangeScreenParametersNotification, NSColor,
    NSFloatingWindowLevel, NSScreen, NSWindow, NSWindowCollectionBehavior, NSWindowDidBecomeKeyNotification,
    NSWindowDidExitFullScreenNotification, NSWindowStyleMask, NSWorkspace, NSWorkspaceScreensDidSleepNotification,
    NSWorkspaceSessionDidResignActiveNotification, NSWorkspaceWillSleepNotification,
};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSNotificationName, NSOperationQueue, NSPoint, NSRect, NSSize};

use super::{
    backstage::{Backstage, Moment, Shell},
    view::{HEIGHT, MARGIN, WIDTH},
};

/// How far the panel stays from the lower edge of what the Dock leaves.
const ABOVE: f64 = 34.0;

pub struct LiveBackstage {
    others: HiddenApps,
    panel: RefCell<Weak<NSWindow>>,
    /// Whether the window should be away. It may be wanted back before it is gone.
    away: Rc<Cell<bool>>,
}

impl LiveBackstage {
    pub fn new(mac: RealMac) -> Self {
        let others = HiddenApps::new(mac, WallpaperFolder::live());
        Self { others, panel: RefCell::default(), away: Rc::default() }
    }
}

fn fade(window: &Retained<NSWindow>, to: f64, seconds: f64, done: Option<Box<dyn Fn()>>) {
    let fading = window.clone();
    let changes = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
        // SAFETY: AppKit's own, alive during this call.
        unsafe { context.as_ref() }.setDuration(seconds);
        fading.animator().setAlphaValue(to);
    });
    let done = done.map(RcBlock::new);
    NSAnimationContext::runAnimationGroup_completionHandler(&changes, done.as_deref());
}

fn screen(display: Option<&DisplayInfo>, main: MainThreadMarker) -> Option<Retained<NSScreen>> {
    let is_it = |screen: &Retained<NSScreen>| {
        let frame = screen.frame();
        display.is_some_and(|display| {
            let known = display.frame;
            (frame.origin.x, frame.origin.y, frame.size.width, frame.size.height) == (known.x, known.y, known.width, known.height)
        })
    };
    NSScreen::screens(main).iter().find(is_it).or_else(|| NSScreen::mainScreen(main))
}

impl Backstage for LiveBackstage {
    fn hide_others(&self) {
        self.others.hide();
    }

    fn bring_others_back(&self) {
        self.others.bring_back();
    }

    fn take_off(&self, home: &Shell) {
        let Some(window) = &home.0 else { return };
        self.away.set(true);
        let (going, away, panel) = (window.clone(), self.away.clone(), self.panel.borrow().clone());
        let done = move || {
            if away.get() {
                going.orderOut(None);
                // Or the keys can go nowhere now.
                if let Some(panel) = panel.load() {
                    panel.makeKeyWindow();
                }
            }
        };
        fade(window, 0.0, 0.18, Some(Box::new(done)));
    }

    fn bring_back(&self, home: &Shell) {
        self.away.set(false);
        let Some(window) = &home.0 else { return };
        window.setAlphaValue(0.0);
        window.makeKeyAndOrderFront(None);
        if let Some(main) = MainThreadMarker::new() {
            NSApplication::sharedApplication(main).activate();
        }
        fade(window, 1.0, 0.22, None);
    }

    fn is_full_screen(&self, home: &Shell) -> bool {
        home.0.as_ref().is_some_and(|window| window.styleMask().contains(NSWindowStyleMask::FullScreen))
    }

    fn toggle_full_screen(&self, home: &Shell) {
        if let Some(window) = &home.0 {
            window.toggleFullScreen(None);
        }
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn show_panel(&self, panel: &Shell, display: Option<&DisplayInfo>) {
        let Some(window) = &panel.0 else { return };
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        window.setHasShadow(false);
        window.setLevel(NSFloatingWindowLevel);
        window.setHidesOnDeactivate(false);
        window.setMovableByWindowBackground(false);
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        self.place_panel(panel, display);
        window.makeKeyAndOrderFront(None);
        self.panel.replace(Weak::from_retained(window));
    }

    fn place_panel(&self, panel: &Shell, display: Option<&DisplayInfo>) {
        let (Some(window), Some(main)) = (&panel.0, MainThreadMarker::new()) else { return };
        let Some(screen) = screen(display, main) else { return };
        let (room, margin) = (screen.visibleFrame(), f64::from(MARGIN));
        let width = f64::from(WIDTH).min(room.size.width - 48.0) + margin * 2.0;
        let origin = NSPoint::new(room.origin.x + (room.size.width - width) / 2.0, room.origin.y + ABOVE - margin);
        window.setFrame_display(NSRect::new(origin, NSSize::new(width, f64::from(HEIGHT))), true);
    }

    fn watch(&self, home: &Shell, tell: Sender<Moment>) -> Box<dyn Any> {
        let say = |moment: Moment| {
            let tell = tell.clone();
            move || _ = tell.try_send(moment)
        };
        let (workspace, own) = (NSWorkspace::sharedWorkspace().notificationCenter(), NSNotificationCenter::defaultCenter());
        let window = home.0.as_deref();
        let away = self.away.clone();
        let back = say(Moment::WindowIsBack);
        // SAFETY: constants of AppKit.
        let names = unsafe {
            [
                NSWorkspaceScreensDidSleepNotification,
                NSWorkspaceWillSleepNotification,
                NSWorkspaceSessionDidResignActiveNotification,
                NSApplicationDidChangeScreenParametersNotification,
                NSWindowDidExitFullScreenNotification,
                NSWindowDidBecomeKeyNotification,
            ]
        };
        // A center of macOS's own holds news back while Freshcoat isn't in front, unless it is asked not to.
        let locks = SystemWatch::new(&["com.apple.screenIsLocked"], say(Moment::Sleeps));
        let observers = [
            Observer::new(&workspace, names[0], None, say(Moment::Sleeps)),
            Observer::new(&workspace, names[1], None, say(Moment::Sleeps)),
            Observer::new(&workspace, names[2], None, say(Moment::Sleeps)),
            Observer::new(&own, names[3], None, say(Moment::DisplaysChanged)),
            Observer::new(&own, names[4], window, say(Moment::LeftFullScreen)),
            // The panel took the keys before the window began to go, so only you can have asked for it. It may still be
            // fading out: that must not take it away any more.
            Observer::new(&own, names[5], window, move || {
                if away.replace(false) {
                    back();
                }
            }),
        ];
        Box::new((locks, observers))
    }
}

struct Observer {
    center: Retained<NSNotificationCenter>,
    token: Retained<ProtocolObject<dyn NSObjectProtocol>>,
}

impl Observer {
    fn new(center: &Retained<NSNotificationCenter>, name: &NSNotificationName, of: Option<&NSWindow>, heard: impl Fn() + 'static) -> Self {
        let block = RcBlock::new(move |_: NonNull<NSNotification>| heard());
        let of: Option<&AnyObject> = of.map(|window| window.as_ref());
        // SAFETY: on the main queue, so the block stays on the thread it was made on.
        let token =
            unsafe { center.addObserverForName_object_queue_usingBlock(Some(name), of, Some(&NSOperationQueue::mainQueue()), &block) };
        Self { center: center.clone(), token }
    }
}

impl Drop for Observer {
    fn drop(&mut self) {
        // SAFETY: the token is what this center gave us.
        unsafe { self.center.removeObserver((*self.token).as_ref()) };
    }
}

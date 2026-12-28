//! Everything a try-on does to this Mac besides the wallpaper: hiding, fading, coming back. In a lab or a test it is only
//! written down.

use std::{
    any::Any,
    cell::{Cell, RefCell},
};

use async_channel::Sender;
use freshcoat_kit::DisplayInfo;
use gpui::Window;
use objc2::rc::Retained;
use objc2_app_kit::{NSView, NSWindow};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// The window macOS knows a gpui window as.
#[derive(Clone)]
pub struct Shell(pub(super) Option<Retained<NSWindow>>);

impl Shell {
    pub fn of(window: &Window) -> Self {
        let Ok(handle) = HasWindowHandle::window_handle(window) else { return Self(None) };
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return Self(None) };
        // SAFETY: gpui's own view, alive as long as its window.
        Self(unsafe { handle.ns_view.cast::<NSView>().as_ref() }.window())
    }
}

/// What a try-on hears of while it is up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    /// The screens or the Mac go to sleep, or the session is locked: nobody looks any more.
    Sleeps,
    /// One was connected or unplugged, or has another size.
    DisplaysChanged,
    LeftFullScreen,
    /// Freshcoat's window was asked for while it was away.
    WindowIsBack,
}

pub trait Backstage {
    /// Hides the other apps, and remembers which of them could be seen.
    fn hide_others(&self);
    /// Shows those again. Nothing happens when it did that already.
    fn bring_others_back(&self);
    /// Fades Freshcoat's window out and takes it off the screen.
    fn take_off(&self, home: &Shell);
    /// Puts it back, in front, and fades it in.
    fn bring_back(&self, home: &Shell);
    fn is_full_screen(&self, home: &Shell) -> bool;
    /// Goes in or out. `Moment::LeftFullScreen` comes when it is out.
    fn toggle_full_screen(&self, home: &Shell);
    /// Whether the panel has a window of its own. Without one, whoever has the session shows it.
    fn has_panel(&self) -> bool;
    /// Makes a window the panel: over every app and Space, and it takes the keys.
    fn show_panel(&self, panel: &Shell, display: Option<&DisplayInfo>);
    /// At the bottom of its display.
    fn place_panel(&self, panel: &Shell, display: Option<&DisplayInfo>);
    /// Tells `tell` until what it returns is dropped.
    fn watch(&self, home: &Shell, tell: Sender<Moment>) -> Box<dyn Any>;
}

/// Touches nothing. `say` plays what macOS would tell.
#[derive(Default)]
pub struct RecordingBackstage {
    pub acts: RefCell<Vec<&'static str>>,
    pub full_screen: Cell<bool>,
    /// Never leaves full screen, as when macOS refuses.
    pub is_stuck: Cell<bool>,
    tell: RefCell<Option<Sender<Moment>>>,
}

impl RecordingBackstage {
    fn act(&self, act: &'static str) {
        self.acts.borrow_mut().push(act);
    }

    pub fn say(&self, moment: Moment) {
        if let Some(tell) = &*self.tell.borrow() {
            tell.try_send(moment).ok();
        }
    }
}

impl Backstage for RecordingBackstage {
    fn hide_others(&self) {
        self.act("hide others");
    }
    fn bring_others_back(&self) {
        self.act("bring others back");
    }
    fn take_off(&self, _: &Shell) {
        self.act("take off");
    }
    fn bring_back(&self, _: &Shell) {
        self.act("bring back");
    }
    fn is_full_screen(&self, _: &Shell) -> bool {
        self.full_screen.get()
    }
    fn toggle_full_screen(&self, _: &Shell) {
        self.act("toggle full screen");
        if !self.is_stuck.get() && self.full_screen.replace(!self.full_screen.get()) {
            self.say(Moment::LeftFullScreen);
        }
    }
    fn has_panel(&self) -> bool {
        false
    }
    fn show_panel(&self, _: &Shell, _: Option<&DisplayInfo>) {
        self.act("show panel");
    }
    fn place_panel(&self, _: &Shell, _: Option<&DisplayInfo>) {
        self.act("place panel");
    }
    fn watch(&self, _: &Shell, tell: Sender<Moment>) -> Box<dyn Any> {
        self.tell.replace(Some(tell));
        Box::new(())
    }
}

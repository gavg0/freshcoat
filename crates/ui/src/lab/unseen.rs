//! What keeps a driven window out of everybody's way and drawing all the same.

use std::{cell::RefCell, ptr::NonNull, sync::Once, time::Duration};

use gpui::{App, Window};
use objc2::{
    ClassType, MainThreadMarker, msg_send,
    rc::Retained,
    runtime::{AnyObject, Imp, Sel},
    sel,
};
use objc2_app_kit::{NSScreen, NSView, NSWindow, NSWindowCollectionBehavior, NSWindowOcclusionState};
use objc2_foundation::{NSNotFound, NSRange, NSString};
use objc2_quartz_core::CADisplayLink;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

type Seen = unsafe extern "C-unwind" fn(NonNull<AnyObject>, Sel) -> NSWindowOcclusionState;
type Tick = (Retained<AnyObject>, Sel, Retained<CADisplayLink>);
type Link = unsafe extern "C-unwind" fn(NonNull<AnyObject>, Sel, *mut AnyObject, Sel) -> *mut CADisplayLink;

thread_local! {
    static TICKS: RefCell<Vec<Tick>> = const { RefCell::new(Vec::new()) };
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    safe fn CGMainDisplayID() -> u32;
    safe fn CGDisplayIsAsleep(display: u32) -> u32;
}

/// Covered windows count as seen, and their frames come from the screen's clock instead of their view's, which stops with
/// the view.
pub(super) fn draw_unseen() {
    unsafe extern "C-unwind" fn seen(_: NonNull<AnyObject>, _: Sel) -> NSWindowOcclusionState {
        NSWindowOcclusionState::Visible
    }
    unsafe extern "C-unwind" fn link(_: NonNull<AnyObject>, _: Sel, target: *mut AnyObject, tick: Sel) -> *mut CADisplayLink {
        let Some(screen) = MainThreadMarker::new().and_then(NSScreen::mainScreen) else { return std::ptr::null_mut() };
        let link: *mut CADisplayLink = unsafe { msg_send![&*screen, displayLinkWithTarget: target, selector: tick] };
        // The caller keeps both for as long as the window is there.
        if let (Some(target), Some(link)) = unsafe { (Retained::retain(target), Retained::retain(link)) } {
            TICKS.with_borrow_mut(|ticks| {
                ticks.retain(|(known, ..)| Retained::as_ptr(known) != Retained::as_ptr(&target));
                ticks.push((target, tick, link));
            });
        }
        link
    }
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let window = NSWindow::class().instance_method(sel!(occlusionState));
        let view = NSView::class().instance_method(sel!(displayLinkWithTarget:selector:));
        // Both have the signature of the method they stand in for.
        unsafe {
            window.map(|method| method.set_implementation(std::mem::transmute::<Seen, Imp>(seen)));
            view.map(|method| method.set_implementation(std::mem::transmute::<Link, Imp>(link)));
        }
    });
}

pub(super) fn view(window: &Window) -> Option<Retained<NSView>> {
    let RawWindowHandle::AppKit(handle) = HasWindowHandle::window_handle(window).ok()?.as_raw() else { return None };
    // gpui's own view, alive as long as its window.
    unsafe { Retained::retain(handle.ns_view.cast::<NSView>().as_ptr()) }
}

/// What an input method says while a word isn't done: `NSTextInputClient`, which gpui's view is.
pub(super) fn mark(view: &NSView, text: &str) {
    let text = NSString::from_str(text);
    let caret = NSRange::new(text.length(), 0);
    let nowhere = NSRange::new(NSNotFound as usize, 0);
    let _: () = unsafe { msg_send![view, setMarkedText: &*text, selectedRange: caret, replacementRange: nowhere] };
}

/// Behind everything on every Space, and no mouse can reach it.
pub(super) fn go_behind(window: &mut Window, cx: &mut App) {
    let Some(shell) = view(window).and_then(|view| view.window()) else { return };
    shell.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary);
    shell.setIgnoresMouseEvents(true);
    cx.defer(move |_| shell.orderBack(None));
    tick_while_the_screen_sleeps(cx);
}

/// A sleeping screen has no clock, and nothing would move or be drawn.
fn tick_while_the_screen_sleeps(cx: &mut App) {
    cx.spawn(async |cx| {
        loop {
            cx.background_executor().timer(Duration::from_micros(8300)).await;
            if CGDisplayIsAsleep(CGMainDisplayID()) == 0 {
                continue;
            }
            for (target, tick, link) in TICKS.with_borrow(Clone::clone) {
                if !link.isPaused() {
                    // What a display link sends its target.
                    let _: () = unsafe { objc2::runtime::MessageReceiver::send_message(&*target, tick, (&*link,)) };
                }
            }
        }
    })
    .detach();
}

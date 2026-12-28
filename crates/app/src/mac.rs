//! The little of AppKit the window and the start need.

use std::{cell::OnceCell, future::Future, mem, ptr::NonNull};

use block2::RcBlock;
use gpui::Window;
use objc2::{
    ffi, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Imp, NSObjectProtocol, ProtocolObject, Sel},
    sel,
};
use objc2_app_kit::{
    NSApplication, NSApplicationTerminateReply, NSRunningApplication, NSView, NSWindow, NSWindowDidExitFullScreenNotification,
};
use objc2_foundation::{
    MainThreadMarker, NSAppleEventDescriptor, NSAppleEventManager, NSBundle, NSNotification, NSNotificationCenter, NSOperationQueue,
    NSString,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

const fn code(name: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*name)
}

/// Whether macOS opened Freshcoat after a login. Only answers while the app is launching.
pub fn launched_at_login() -> bool {
    let Some(event) = NSAppleEventManager::sharedAppleEventManager().currentAppleEvent() else { return false };
    // Asked by hand, because the crate has these methods only together with one we have no other use for.
    // SAFETY: the signatures are those of NSAppleEventDescriptor.h, where the codes are `UInt32`.
    let (id, reason): (u32, Option<Retained<NSAppleEventDescriptor>>) =
        unsafe { (msg_send![&event, eventID], msg_send![&event, paramDescriptorForKeyword: code(b"prdt")]) };
    // SAFETY: as above.
    let reason: Option<u32> = reason.map(|reason| unsafe { msg_send![&reason, enumCodeValue] });
    id == code(b"oapp") && reason == Some(code(b"lgit"))
}

thread_local! {
    static LEAVES: OnceCell<Box<dyn Fn()>> = const { OnceCell::new() };
}

/// Quit in the Dock's menu and ⌘Q in the app switcher, which is the Dock's too, do what ⌘Q does here. Whoever else ends an app,
/// like a logout or an update, means it. gpui's delegate doesn't answer that question, so it learns to.
pub fn on_quit_in_the_dock(leave: impl Fn() + 'static) {
    let delegate = MainThreadMarker::new().and_then(|main| NSApplication::sharedApplication(main).delegate());
    let Some(delegate) = delegate else { return };
    LEAVES.with(|leaves| _ = leaves.set(Box::new(leave)));
    let answer: extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) -> NSApplicationTerminateReply = should_terminate;
    // SAFETY: the signature is that of NSApplication.h, where the answer is an `NSUInteger`, and the class is gpui's own.
    unsafe {
        let class: *const AnyClass = msg_send![&delegate, class];
        let answer = mem::transmute::<extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) -> NSApplicationTerminateReply, Imp>(answer);
        ffi::class_addMethod(class.cast_mut(), sel!(applicationShouldTerminate:), answer, c"Q@:@".as_ptr());
    }
}

extern "C-unwind" fn should_terminate(_: &AnyObject, _: Sel, _: *mut AnyObject) -> NSApplicationTerminateReply {
    let leaves = is_asked_by_the_dock() && LEAVES.with(|leaves| leaves.get().inspect(|leave| leave()).is_some());
    if leaves { NSApplicationTerminateReply::TerminateCancel } else { NSApplicationTerminateReply::TerminateNow }
}

fn is_asked_by_the_dock() -> bool {
    let Some(event) = NSAppleEventManager::sharedAppleEventManager().currentAppleEvent() else { return false };
    // SAFETY: as in `launched_at_login`.
    let sender: Option<Retained<NSAppleEventDescriptor>> = unsafe { msg_send![&event, attributeDescriptorForKeyword: code(b"spid")] };
    let sender = sender.and_then(|sender| NSRunningApplication::runningApplicationWithProcessIdentifier(sender.int32Value()));
    sender.and_then(|sender| sender.bundleIdentifier()).is_some_and(|id| id.to_string() == "com.apple.dock")
}

/// The build number, which only a bundled app has.
pub fn build_number() -> Option<String> {
    let info = NSBundle::mainBundle().objectForInfoDictionaryKey(&NSString::from_str("CFBundleVersion"))?;
    info.downcast::<NSString>().ok().map(|number| number.to_string())
}

fn shell(window: &Window) -> Option<Retained<NSWindow>> {
    let RawWindowHandle::AppKit(handle) = HasWindowHandle::window_handle(window).ok()?.as_raw() else { return None };
    // SAFETY: gpui's own view, alive as long as its window.
    unsafe { handle.ns_view.cast::<NSView>().as_ref() }.window()
}

/// The Window menu has an entry of its own for the window, which also works while it is hidden.
pub fn leave_window_menu(window: &Window) {
    if let Some(shell) = shell(window) {
        shell.setExcludedFromWindowsMenu(true);
    }
}

/// Takes the window off the screen without closing it.
pub fn hide(window: &Window) {
    if let Some(shell) = shell(window) {
        shell.orderOut(None);
    }
}

struct Observer(Retained<ProtocolObject<dyn NSObjectProtocol>>);

impl Drop for Observer {
    fn drop(&mut self) {
        // SAFETY: the token is what this center gave us.
        unsafe { NSNotificationCenter::defaultCenter().removeObserver((*self.0).as_ref()) };
    }
}

/// Ends when the window has left full screen, the way there included. Listens from this call on.
pub fn left_full_screen(window: &Window) -> impl Future<Output = ()> + use<> {
    let (tell, heard) = async_channel::bounded(1);
    let observer = shell(window).map(|shell| {
        let block = RcBlock::new(move |_: NonNull<NSNotification>| _ = tell.try_send(()));
        // SAFETY: on the main queue, so the block stays on the thread it was made on.
        Observer(unsafe {
            NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                Some(NSWindowDidExitFullScreenNotification),
                Some(&shell),
                Some(&NSOperationQueue::mainQueue()),
                &block,
            )
        })
    });
    async move {
        heard.recv().await.ok();
        drop(observer);
    }
}

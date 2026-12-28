use std::{ops::Deref, rc::Rc};

use objc2::{AnyThread, DefinedClass, define_class, msg_send, rc::Retained, runtime::NSObject, sel};
use objc2_core_foundation::{
    CFPreferencesCopyValue, CFString, kCFPreferencesAnyApplication, kCFPreferencesAnyHost, kCFPreferencesCurrentUser,
};
use objc2_foundation::{NSDistributedNotificationCenter, NSNotification, NSNotificationSuspensionBehavior, NSString};

use crate::plist::Value;

/// Whether macOS is dark. Freshcoat forces a look of its own, so the app's own appearance doesn't say.
pub struct MacAppearance;

impl MacAppearance {
    pub fn is_dark() -> bool {
        global("AppleInterfaceStyle").as_ref().and_then(Value::text) == Some("Dark")
    }

    /// Calls back when macOS switches, for as long as the returned value lives. `is_dark` can still say the old one then.
    pub fn watch(changed: impl Fn() + 'static) -> SystemWatch {
        SystemWatch::new(&["AppleInterfaceThemeChangedNotification"], changed)
    }
}

/// What System Settings keeps for all apps.
pub(crate) fn global(key: &str) -> Option<Value> {
    // SAFETY: constants of CoreFoundation.
    let (domain, user, host) = unsafe { (kCFPreferencesAnyApplication, kCFPreferencesCurrentUser, kCFPreferencesAnyHost) };
    let value = CFPreferencesCopyValue(&CFString::from_str(key), domain, user, host)?;
    Value::from_object(value.deref().as_ref())
}

struct Ears(Rc<dyn Fn()>);

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and nothing here implements Drop.
    #[unsafe(super(NSObject))]
    #[name = "FreshcoatSystemEar"]
    #[ivars = Ears]
    struct Ear;

    impl Ear {
        #[unsafe(method(tell:))]
        fn tell(&self, _: &NSNotification) {
            let changed = self.ivars().0.clone();
            changed();
        }
    }
);

/// Calls back on the main thread when this or another process says something changed, until it is dropped.
pub struct SystemWatch(Retained<Ear>);

impl SystemWatch {
    /// `names` are those of distributed notifications.
    pub fn new(names: &[&str], changed: impl Fn() + 'static) -> Self {
        let ear = Ear::alloc().set_ivars(Ears(Rc::new(changed)));
        // SAFETY: NSObject's init has this signature.
        let ear: Retained<Ear> = unsafe { msg_send![super(ear), init] };
        for name in names {
            // SAFETY: the selector takes one notification, and the observer is removed before it goes.
            unsafe {
                // Otherwise it can wait until the app is in front.
                NSDistributedNotificationCenter::defaultCenter().addObserver_selector_name_object_suspensionBehavior(
                    &ear,
                    sel!(tell:),
                    Some(&NSString::from_str(name)),
                    None,
                    NSNotificationSuspensionBehavior::DeliverImmediately,
                );
            }
        }
        Self(ear)
    }
}

impl Drop for SystemWatch {
    fn drop(&mut self) {
        // SAFETY: it was added above.
        unsafe { NSDistributedNotificationCenter::defaultCenter().removeObserver(&self.0) };
    }
}

//! One Freshcoat at a time for one library: two engines would fight over the desktop.

use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, Write},
    path::Path,
    thread::sleep,
    time::Duration,
};

use objc2::{AnyThread, DefinedClass, define_class, msg_send, rc::Retained, runtime::NSObject, sel};
use objc2_foundation::{NSDistributedNotificationCenter, NSNotification, NSNotificationSuspensionBehavior, NSString};

const KNOCK: &str = "dev.gavg.freshcoat.open";

/// What a copy that runs from the disk image leaves in the lock.
const VISITING: &str = "visiting";

/// Holds the library until it is dropped or the process ends, however it ends.
#[derive(Debug)]
pub struct OnlyOne {
    _lock: File,
}

#[derive(Debug)]
pub enum Claim {
    Mine(OnlyOne),
    /// Another Freshcoat has it, and one that is only visiting leaves when somebody knocks.
    Taken {
        leaves: bool,
    },
}

impl OnlyOne {
    pub fn claim(library: &Path, is_visiting: bool) -> io::Result<Claim> {
        fs::create_dir_all(library)?;
        let file = library.join("running");
        let mut lock = OpenOptions::new().create(true).truncate(false).write(true).open(&file)?;
        match lock.try_lock() {
            Ok(()) => {
                lock.set_len(0)?;
                write!(lock, "{} {}", std::process::id(), if is_visiting { VISITING } else { "" })?;
                Ok(Claim::Mine(Self { _lock: lock }))
            }
            Err(TryLockError::WouldBlock) => Ok(Claim::Taken { leaves: fs::read_to_string(file)?.ends_with(VISITING) }),
            Err(TryLockError::Error(error)) => Err(error),
        }
    }

    /// The library, or None when the Freshcoat that has it was told to show itself. The installed copy takes over from one that
    /// was opened inside the disk image.
    pub fn claim_or_knock(library: &Path, is_visiting: bool) -> io::Result<Option<Self>> {
        let mut claim = Self::claim(library, is_visiting)?;
        if let Claim::Taken { leaves } = claim {
            knock(library);
            for _ in 0..if leaves && !is_visiting { 50 } else { 0 } {
                sleep(Duration::from_millis(100));
                claim = Self::claim(library, is_visiting)?;
                if matches!(claim, Claim::Mine(_)) {
                    break;
                }
            }
        }
        Ok(match claim {
            Claim::Mine(only) => Some(only),
            Claim::Taken { .. } => None,
        })
    }
}

/// Asks the Freshcoat that has this library to show its window.
fn knock(library: &Path) {
    // SAFETY: the object is a string, and there is no dictionary.
    unsafe {
        NSDistributedNotificationCenter::defaultCenter().postNotificationName_object_userInfo_deliverImmediately(
            &NSString::from_str(KNOCK),
            Some(&name_of(library)),
            None,
            true,
        );
    }
}

fn name_of(library: &Path) -> Retained<NSString> {
    NSString::from_str(&library.canonicalize().unwrap_or_else(|_| library.to_owned()).to_string_lossy())
}

struct Heard(Box<dyn Fn()>);

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and nothing here implements Drop.
    #[unsafe(super(NSObject))]
    #[name = "FreshcoatDoor"]
    #[ivars = Heard]
    struct Ear;

    impl Ear {
        #[unsafe(method(knocked:))]
        fn knocked(&self, _: &NSNotification) {
            (self.ivars().0)();
        }
    }
);

/// Hears `knock` until it is dropped. Calls back on the main thread.
pub struct Door(Retained<Ear>);

impl Door {
    pub fn new(library: &Path, knocked: impl Fn() + 'static) -> Self {
        let ear = Ear::alloc().set_ivars(Heard(Box::new(knocked)));
        // SAFETY: NSObject's init has this signature.
        let ear: Retained<Ear> = unsafe { msg_send![super(ear), init] };
        // SAFETY: the selector takes one notification, and the observer is removed before it goes.
        unsafe {
            NSDistributedNotificationCenter::defaultCenter().addObserver_selector_name_object_suspensionBehavior(
                &ear,
                sel!(knocked:),
                Some(&NSString::from_str(KNOCK)),
                Some(&name_of(library)),
                NSNotificationSuspensionBehavior::DeliverImmediately,
            );
        }
        Self(ear)
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        // SAFETY: it was added above.
        unsafe { NSDistributedNotificationCenter::defaultCenter().removeObserver(&self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_has_one_freshcoat() {
        let folder = std::env::temp_dir().join(format!("freshcoat-only-one-{}", std::process::id()));
        for leaves in [false, true] {
            let first = OnlyOne::claim(&folder, leaves);
            assert!(matches!(first, Ok(Claim::Mine(_))));
            assert!(matches!(OnlyOne::claim(&folder, false), Ok(Claim::Taken { leaves: says }) if says == leaves));
            drop(first);
        }
        assert!(matches!(OnlyOne::claim(&folder, false), Ok(Claim::Mine(_))));
        fs::remove_dir_all(folder).ok();
    }
}

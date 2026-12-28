use std::{ffi::CString, mem::MaybeUninit};

use objc2_foundation::NSBundle;

/// The one key to everything that changes this Mac: the desktop, the accent, the login item. Only the bundled app gets it,
/// so a test, an example or a lab window can't touch any of them, whatever it calls.
#[derive(Clone, Copy, Debug)]
pub struct RealMac(());

impl RealMac {
    /// A copy of your own has another id and name: `scripts/bundle.sh` sets both while it compiles.
    pub const BUNDLE_ID: &'static str = match option_env!("FRESHCOAT_ID") {
        Some(id) => id,
        None => "dev.gavg.freshcoat",
    };

    /// What the app and the folder of its library are called.
    pub const NAME: &'static str = match option_env!("FRESHCOAT_NAME") {
        Some(name) => name,
        None => "Freshcoat",
    };

    /// None unless this process is Freshcoat.app itself.
    pub fn claim() -> Option<RealMac> {
        let id = NSBundle::mainBundle().bundleIdentifier().map(|id| id.to_string());
        Self::granted(id.as_deref())
    }

    fn granted(bundle: Option<&str>) -> Option<RealMac> {
        (!cfg!(test) && bundle == Some(Self::BUNDLE_ID)).then_some(RealMac(()))
    }
}

/// Whether this copy can't stay where it is: opened inside the disk image, or put on a read-only volume of its own by macOS.
pub fn is_visiting() -> bool {
    is_read_only(&NSBundle::mainBundle().bundlePath().to_string())
}

fn is_read_only(path: &str) -> bool {
    let Ok(path) = CString::new(path) else { return false };
    let mut volume = MaybeUninit::<libc::statfs>::uninit();
    // SAFETY: the path ends in a zero, and the answer is only read when there is one.
    unsafe { libc::statfs(path.as_ptr(), volume.as_mut_ptr()) == 0 && volume.assume_init().f_flags & libc::MNT_RDONLY as u32 != 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_but_the_app_gets_the_key() {
        assert!(RealMac::claim().is_none());
        assert!(RealMac::granted(Some(RealMac::BUNDLE_ID)).is_none());
    }

    #[test]
    fn only_a_read_only_volume_is_a_visit() {
        assert!(is_read_only("/System/Library"));
        assert!(!is_read_only("/Applications"));
        assert!(!is_read_only(&std::env::temp_dir().to_string_lossy()));
    }
}

use objc2_service_management::{SMAppService, SMAppServiceStatus};

use crate::real::{RealMac, is_visiting};

/// Whether Freshcoat opens by itself after you log in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginItemStatus {
    Off,
    On,
    /// Switched on here, but switched off in System Settings, General, Login Items.
    NeedsApproval,
    /// This copy runs from a disk image, and macOS can't start that after a login.
    Unknown,
}

pub struct LoginItem;

impl LoginItem {
    pub fn status() -> LoginItemStatus {
        // SAFETY: asks about this app and has no conditions.
        match unsafe { SMAppService::mainAppService().status() } {
            SMAppServiceStatus::Enabled => LoginItemStatus::On,
            SMAppServiceStatus::RequiresApproval => LoginItemStatus::NeedsApproval,
            _ if is_visiting() => LoginItemStatus::Unknown,
            // `NotFound` is what macOS says about an app that was never registered.
            _ => LoginItemStatus::Off,
        }
    }

    pub fn register(_: RealMac) -> Result<(), String> {
        // SAFETY: about this app, and has no conditions.
        unsafe { SMAppService::mainAppService().registerAndReturnError() }.map_err(|error| error.localizedDescription().to_string())
    }

    pub fn unregister(_: RealMac) -> Result<(), String> {
        // SAFETY: as above.
        unsafe { SMAppService::mainAppService().unregisterAndReturnError() }.map_err(|error| error.localizedDescription().to_string())
    }

    /// Where `NeedsApproval` is solved.
    pub fn open_settings(_: RealMac) {
        // SAFETY: only opens System Settings.
        unsafe { SMAppService::openSystemSettingsLoginItems() };
    }
}

//! Whether this Mac has a battery, runs on it, saves power or is too warm.

use std::{
    ffi::{CStr, c_char, c_void},
    sync::LazyLock,
};

use objc2_foundation::{NSProcessInfo, NSProcessInfoThermalState};

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    safe fn IOPSGetTimeRemainingEstimate() -> f64;
    fn IOServiceMatching(name: *const c_char) -> *mut c_void;
    /// Takes `matching` over.
    fn IOServiceGetMatchingService(port: u32, matching: *mut c_void) -> u32;
    safe fn IOObjectRelease(object: u32) -> i32;
}

/// What macOS estimates while power comes from the wall. On battery it is a time, or -1 as long as it doesn't know one.
const UNLIMITED: f64 = -2.0;
const BATTERY: &CStr = c"AppleSmartBattery";

/// Why no film is made now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rest {
    LowPower,
    Hot,
    /// Only by your wish: see `FilmSetup::only_plugged_in`.
    Battery,
}

/// What holds this Mac back, whatever was chosen: pictures don't move then either.
pub fn mac_rests() -> Option<Rest> {
    let about = NSProcessInfo::processInfo();
    if about.isLowPowerModeEnabled() {
        return Some(Rest::LowPower);
    }
    let heat = about.thermalState();
    (heat == NSProcessInfoThermalState::Serious || heat == NSProcessInfoThermalState::Critical).then_some(Rest::Hot)
}

pub fn is_on_battery() -> bool {
    IOPSGetTimeRemainingEstimate() != UNLIMITED
}

pub fn has_battery() -> bool {
    static HAS: LazyLock<bool> = LazyLock::new(|| {
        let service = unsafe { IOServiceGetMatchingService(0, IOServiceMatching(BATTERY.as_ptr())) };
        service != 0 && {
            IOObjectRelease(service);
            true
        }
    });
    *HAS
}

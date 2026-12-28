//! macOS's accent as it is set now, and setting it. The colours themselves are `freshcoat_render::MacAccent`.

use std::ops::Deref;

use freshcoat_kit::WallpaperFolder;
use freshcoat_render::{AccentMatch, AccentSetup, MacAccent};
use objc2_core_foundation::{
    CFPreferencesSetValue, CFPreferencesSynchronize, CFString, kCFPreferencesAnyApplication, kCFPreferencesAnyHost,
    kCFPreferencesCurrentUser,
};
use objc2_foundation::{NSDistributedNotificationCenter, NSString};

use crate::{
    appearance::{SystemWatch, global},
    plist::Value,
    real::RealMac,
};

/// System Settings posts the first for an accent and the second for a highlight.
const CHANGES: [&str; 2] = ["AppleAquaColorVariantChanged", "AppleColorPreferencesChangedNotification"];

/// What System Settings has now. None is Multicolour, or one this version doesn't know.
pub fn current() -> Option<MacAccent> {
    current_setup().accent.and_then(MacAccent::from_raw_value)
}

pub fn current_setup() -> AccentSetup {
    AccentSetup {
        accent: global("AppleAccentColor").as_ref().and_then(Value::int),
        highlight: global("AppleHighlightColor").as_ref().and_then(Value::text).map(str::to_owned),
    }
}

/// Calls back when the accent changes, here or in System Settings, for as long as the returned value lives.
pub fn watch(changed: impl Fn() + 'static) -> SystemWatch {
    SystemWatch::new(&CHANGES, changed)
}

/// Sets it for the whole Mac, like a click in System Settings.
pub fn apply(mac: RealMac, accent: MacAccent, folder: &WallpaperFolder) {
    apply_setup(mac, &current_setup().with(accent, AccentMatch::read(folder).as_ref()));
}

/// The same with an accent and a highlight as they were at some time.
pub fn apply_setup(_: RealMac, setup: &AccentSetup) {
    // SAFETY: constants of CoreFoundation, and every value is of the type macOS keeps under that key.
    unsafe {
        let (domain, user, host) = (kCFPreferencesAnyApplication, kCFPreferencesCurrentUser, kCFPreferencesAnyHost);
        for (key, value) in values(setup) {
            let value = value.map(|value| value.to_object());
            CFPreferencesSetValue(&CFString::from_str(key), value.as_deref().map(|value| &*(&raw const *value).cast()), domain, user, host);
        }
        CFPreferencesSynchronize(domain, user, host);
    }
    let center = NSDistributedNotificationCenter::defaultCenter();
    for name in CHANGES {
        // SAFETY: there is no object and no dictionary that could be of a wrong type.
        unsafe { center.deref().postNotificationName_object_userInfo_deliverImmediately(&NSString::from_str(name), None, None, true) };
    }
}

/// What System Settings writes. None removes the key.
fn values(setup: &AccentSetup) -> [(&'static str, Option<Value>); 3] {
    // Grey window buttons with Graphite.
    let variant = if setup.accent == Some(MacAccent::Graphite.raw_value()) { 6 } else { 1 };
    [
        ("AppleAccentColor", setup.accent.map(Value::Int)),
        ("AppleHighlightColor", setup.highlight.clone().map(Value::Text)),
        ("AppleAquaColorVariant", Some(Value::Int(variant))),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plist::tests::text;

    /// Only what would be written is compared. Nothing is ever written here.
    #[test]
    fn writes_what_system_settings_writes() {
        let written = |setup: &AccentSetup| values(setup).map(|(_, value)| value);
        let (one, grey) = (Some(Value::Int(1)), Some(Value::Int(6)));
        let pink = AccentSetup::default().with(MacAccent::Pink, None);
        assert_eq!(written(&pink), [Some(Value::Int(6)), None, one.clone()]);
        let graphite = AccentSetup::new(Some(6), Some("1.000000 0.749020 0.823529 Pink")).with(MacAccent::Graphite, None);
        assert_eq!(written(&graphite), [Some(Value::Int(-1)), None, grey]);
        let red = AccentSetup::new(Some(-1), Some("0.1 0.2 0.3 Other")).with(MacAccent::Red, None);
        assert_eq!(written(&red), [Some(Value::Int(0)), Some(text("0.1 0.2 0.3 Other")), one.clone()]);
        assert_eq!(written(&AccentSetup::default()), [None, None, one]);
        assert_eq!(values(&red).map(|(key, _)| key), ["AppleAccentColor", "AppleHighlightColor", "AppleAquaColorVariant"]);
    }
}

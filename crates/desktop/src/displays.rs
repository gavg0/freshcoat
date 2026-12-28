use freshcoat_kit::{DisplayInfo, PixelSize, Rect, Size};
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::NSScreen;
use objc2_core_foundation::{CFRetained, CFUUID};
use objc2_core_graphics::{CGDirectDisplayID, CGDisplayIsBuiltin, CGMainDisplayID};
use objc2_foundation::{NSNumber, ns_string};

/// The displays that are connected. Only the main thread can ask; anywhere else there are none.
pub fn connected_displays() -> Vec<DisplayInfo> {
    let read = |screen: Retained<NSScreen>| {
        let number = display_id(&screen)?;
        let frame = screen.frame();
        let is_built_in = CGDisplayIsBuiltin(number);
        let name = if is_built_in { "Built-in display".to_owned() } else { screen.localizedName().to_string() };
        let size = PixelSize::scaled_from(Size::new(frame.size.width, frame.size.height), screen.backingScaleFactor());
        let frame = Rect::new(frame.origin.x, frame.origin.y, frame.size.width, frame.size.height);
        Some(DisplayInfo {
            is_built_in,
            has_notch: screen.safeAreaInsets().top > 0.0,
            is_main: number == CGMainDisplayID(),
            ..DisplayInfo::new(uuid(number)?, name, size, frame)
        })
    };
    screens().into_iter().filter_map(read).collect()
}

fn screens() -> Vec<Retained<NSScreen>> {
    MainThreadMarker::new().map(|main| NSScreen::screens(main).to_vec()).unwrap_or_default()
}

/// The screen with a display's UUID.
pub(crate) fn screen(id: &str) -> Option<Retained<NSScreen>> {
    screens().into_iter().find(|screen| display_id(screen).and_then(uuid).as_deref() == Some(id))
}

pub(crate) fn display_id(screen: &NSScreen) -> Option<CGDirectDisplayID> {
    let number = screen.deviceDescription().objectForKey(ns_string!("NSScreenNumber"))?;
    Some(number.downcast_ref::<NSNumber>()?.unsignedIntValue())
}

#[link(name = "ColorSync", kind = "framework")]
unsafe extern "C-unwind" {
    fn CGDisplayCreateUUIDFromDisplayID(display: CGDirectDisplayID) -> Option<std::ptr::NonNull<CFUUID>>;
}

fn uuid(display: CGDirectDisplayID) -> Option<String> {
    // SAFETY: a Create function, so what it returns is ours to let go of.
    let uuid = unsafe { CFRetained::from_raw(CGDisplayCreateUUIDFromDisplayID(display)?) };
    CFUUID::new_string(None, Some(&uuid)).map(|text| text.to_string())
}

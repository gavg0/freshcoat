use std::{
    any::Any,
    collections::{BTreeSet, HashSet},
    panic::AssertUnwindSafe,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use freshcoat_kit::{Date, DisplayInfo, PixelSize, Recipe, WallpaperFolder};
use freshcoat_render::{AccentSetup, Cancel, PictureCache, PictureTone, RenderError, ToneMeter};
use jiff::tz::TimeZone;
use objc2::{rc::Retained, runtime::AnyObject};
use objc2_app_kit::{NSWorkspace, NSWorkspaceDesktopImageAllowClippingKey, NSWorkspaceDesktopImageScalingKey};
use objc2_foundation::{NSDictionary, NSMutableDictionary, NSString, NSURL};

use crate::{
    accent,
    appearance::MacAppearance,
    displays,
    events::DesktopEvents,
    later::{Later, offload},
    plist::{self, Value},
    real::RealMac,
    spaces::{DesktopSpaces, FrontSpace},
    timer::WallAlarm,
    world::{DesktopEvent, DesktopImage, DesktopWorld},
};

/// This Mac. Without a `RealMac` it reads everything and changes nothing: setting a picture fails and says so.
pub struct LiveWorld {
    mac: Option<RealMac>,
    folder: WallpaperFolder,
    cache: Arc<PictureCache>,
    meter: ToneMeter,
    accent_follows: Box<dyn Fn() -> bool>,
    spaces: Option<DesktopSpaces>,
    alarm: WallAlarm,
}

impl LiveWorld {
    /// `cache` and `meter` are the ones the pages use, so nothing is drawn or measured twice. `accent_follows` is asked fresh
    /// every round.
    pub fn new(mac: Option<RealMac>, cache: Arc<PictureCache>, meter: ToneMeter, accent_follows: impl Fn() -> bool + 'static) -> Self {
        Self {
            mac,
            folder: cache.shelf.folder.clone(),
            cache,
            meter,
            accent_follows: Box::new(accent_follows),
            spaces: mac.and_then(DesktopSpaces::live),
            alarm: WallAlarm::default(),
        }
    }
}

/// Stops a drawing nobody waits for any more.
struct StopOnDrop(Cancel);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

fn drawing<T: Send + 'static>(work: impl FnOnce(&Cancel) -> T + Send + 'static) -> Later<Option<T>> {
    let cancel = Cancel::new();
    let stop = StopOnDrop(cancel.clone());
    let answer = offload(move || work(&cancel));
    Box::pin(async move {
        let answer = answer.await;
        drop(stop);
        answer
    })
}

impl DesktopWorld for LiveWorld {
    fn now(&self) -> Date {
        Date::now()
    }

    fn zone(&self) -> TimeZone {
        TimeZone::system()
    }

    fn displays(&self) -> Vec<DisplayInfo> {
        displays::connected_displays()
    }

    fn full_screen(&self, displays: &[DisplayInfo]) -> BTreeSet<String> {
        FrontSpace::full_screen(displays)
    }

    fn shown(&self, display: &DisplayInfo) -> Option<DesktopImage> {
        let screen = displays::screen(&display.id)?;
        let workspace = NSWorkspace::sharedWorkspace();
        let file = workspace.desktopImageURLForScreen(&screen)?.to_file_path()?;
        let options =
            workspace.desktopImageOptionsForScreen(&screen).map(|options| plist::dict_from(plist::plain(&options))).unwrap_or_default();
        let (scaling, clips) = keys();
        Some(DesktopImage {
            file,
            scaling: options.get(&scaling).and_then(Value::int).and_then(|scaling| u64::try_from(scaling).ok()),
            clips: options.get(&clips).and_then(Value::bool),
        })
    }

    fn set(&self, image: &DesktopImage, display: &DisplayInfo) -> Result<(), String> {
        let mac = self.mac.ok_or("this copy of Freshcoat isn't the installed app.")?;
        set_desktop(mac, image, display)
    }

    fn can_spread(&self) -> bool {
        self.spaces.is_some()
    }

    fn spread(&self, file: &Path, display: &DisplayInfo) {
        let number = displays::screen(&display.id).and_then(|screen| displays::display_id(&screen));
        if let (Some(spaces), Some(number)) = (&self.spaces, number) {
            spaces.spread(file, &display.id, number);
        }
    }

    fn draw(&self, recipe: &Recipe, size: PixelSize) -> Later<Result<PathBuf, RenderError>> {
        let (cache, folder, recipe) = (self.cache.clone(), self.folder.clone(), recipe.clone());
        let answer = drawing(move |cancel| cache.desktop_file(&recipe, size, &folder, cancel));
        Box::pin(async move { answer.await.unwrap_or_else(|| Err(RenderError::Failed("The picture couldn't be drawn.".into()))) })
    }

    fn trim(&self, keeping: HashSet<String>) {
        let folder = self.folder.clone();
        drop(offload(move || PictureCache::trim_desktop(&folder, &keeping)));
    }

    fn is_dark(&self) -> bool {
        MacAppearance::is_dark()
    }

    fn tone(&self, recipe: &Recipe) -> Later<Option<PictureTone>> {
        if let Some(known) = self.meter.known(recipe) {
            return crate::later::now(Some(known));
        }
        let (meter, recipe) = (self.meter.clone(), recipe.clone());
        let answer = drawing(move |cancel| meter.measure(&recipe, cancel));
        Box::pin(async move { answer.await.flatten() })
    }

    fn accent_follows(&self) -> bool {
        (self.accent_follows)()
    }

    fn accent(&self) -> AccentSetup {
        accent::current_setup()
    }

    fn set_accent(&self, setup: &AccentSetup) {
        if let Some(mac) = self.mac {
            accent::apply_setup(mac, setup);
        }
    }

    fn alarm(&self, date: Option<Date>, ring: Rc<dyn Fn()>) {
        self.alarm.set(date, move || ring());
    }

    fn watch(&self, report: Rc<dyn Fn(DesktopEvent)>) -> Box<dyn Any> {
        Box::new(DesktopEvents::new(&self.folder, report))
    }
}

/// The names of the scaling and the clipping option.
fn keys() -> (String, String) {
    // SAFETY: constants of AppKit.
    unsafe { (NSWorkspaceDesktopImageScalingKey.to_string(), NSWorkspaceDesktopImageAllowClippingKey.to_string()) }
}

/// The only place that changes the picture of the Space in front.
fn set_desktop(_: RealMac, image: &DesktopImage, display: &DisplayInfo) -> Result<(), String> {
    // Unplugged a moment ago: the event for that is on its way.
    let Some(screen) = displays::screen(&display.id) else { return Ok(()) };
    let url = NSURL::from_file_path(&image.file).ok_or("its path isn't one macOS can read.")?;
    let workspace = NSWorkspace::sharedWorkspace();
    let options = fitted(workspace.desktopImageOptionsForScreen(&screen).as_deref(), image);
    // SAFETY: the options are the ones macOS gave us, with a number and a bool where it takes those.
    let set = AssertUnwindSafe(|| unsafe { workspace.setDesktopImageURL_forScreen_options_error(&url, &screen, &options) });
    match objc2::exception::catch(set) {
        Ok(done) => done.map_err(|error| error.localizedDescription().to_string()),
        Err(_) => Err("macOS stopped it.".into()),
    }
}

type Options = NSDictionary<NSString, AnyObject>;

/// Everything else stays as it was: the fill colour behind a picture that doesn't cover the display, for one.
fn fitted(options: Option<&Options>, image: &DesktopImage) -> Retained<Options> {
    let fitted = options.map_or_else(NSMutableDictionary::new, NSMutableDictionary::dictionaryWithDictionary);
    let (scaling, clips) = keys();
    for (key, value) in [(scaling, image.scaling.map(|scaling| Value::Int(scaling as i64))), (clips, image.clips.map(Value::Bool))] {
        let key = NSString::from_str(&key);
        match value {
            Some(value) => fitted.insert(&*key, &*value.to_object()),
            None => fitted.removeObjectForKey(&key),
        }
    }
    Retained::into_super(fitted)
}

#[cfg(test)]
mod tests {
    use objc2_app_kit::{NSColor, NSWorkspaceDesktopImageFillColorKey};

    use super::*;

    #[test]
    fn a_new_picture_leaves_the_fill_colour() {
        // SAFETY: a constant of AppKit.
        let fill = unsafe { NSWorkspaceDesktopImageFillColorKey };
        let color = NSColor::colorWithSRGBRed_green_blue_alpha(0.2, 0.4, 0.6, 1.0);
        let mac = NSDictionary::<NSString, AnyObject>::from_slices(&[fill], &[color.as_ref()]);
        let set = fitted(Some(&mac), &DesktopImage::filling("/a.heic"));
        assert_eq!(set.objectForKey(fill).and_then(|kept| kept.downcast::<NSColor>().ok()), Some(color));
        let fit = |options: &Options| {
            let (options, (scaling, clips)) = (plist::dict_from(plist::plain(options)), keys());
            (options.get(&scaling).and_then(Value::int), options.get(&clips).and_then(Value::bool))
        };
        assert_eq!(fit(&set), (Some(3), Some(true)));
        // What macOS didn't say before isn't said now.
        let unknown = DesktopImage { file: "/a.heic".into(), scaling: None, clips: None };
        assert_eq!(fit(&fitted(Some(&set), &unknown)), (None, None));
        assert_eq!(fitted(None, &unknown).len(), 0);
    }
}

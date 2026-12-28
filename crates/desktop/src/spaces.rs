use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap},
    ffi::{CStr, c_void},
    path::Path,
    ptr::NonNull,
    sync::OnceLock,
};

use freshcoat_kit::DisplayInfo;
use objc2_core_foundation::{CFArray, CFDictionary, CFRetained, CFString, CFType};
use objc2_core_graphics::CGDirectDisplayID;
use objc2_foundation::NSProcessInfo;

use crate::{
    plist::{self, Dict, Value},
    real::RealMac,
};

/// Gives desktops that aren't in front their picture. `NSWorkspace` only reaches the Space in front.
///
/// Two functions HIServices exports but doesn't document. They are looked up while running, never linked: without them there
/// is no `DesktopSpaces`, and each Space gets its picture when it comes to the front.
pub(crate) struct DesktopSpaces {
    world: Box<dyn SpaceCalls>,
    given: RefCell<HashMap<(CGDirectDisplayID, String), (String, f64)>>,
}

pub(crate) trait SpaceCalls {
    fn list(&self) -> Vec<Dict>;
    fn read(&self, display: CGDirectDisplayID, space: &str) -> Option<Dict>;
    fn write(&self, display: CGDirectDisplayID, space: &str, options: Dict);
    /// In seconds.
    fn uptime(&self) -> f64;
}

impl DesktopSpaces {
    /// macOS still names the old picture for up to 200 ms after it was given a new one.
    const SETTLES: f64 = 1.0;

    pub fn new(world: Box<dyn SpaceCalls>) -> Self {
        Self { world, given: RefCell::default() }
    }

    pub fn live(mac: RealMac) -> Option<Self> {
        Some(Self::new(Box::new(Calls::find(mac)?)))
    }

    /// Fills every desktop of the display with the file, except the one in front and those that have it already.
    pub fn spread(&self, file: &Path, display: &str, number: CGDirectDisplayID) {
        let name = file_name(file);
        let now = self.world.uptime();
        for uuid in FrontSpace::behind(&self.world.list(), display) {
            let current = self.world.read(number, &uuid);
            let space = (number, uuid);
            let recent = self.given.borrow().get(&space).filter(|(_, at)| now - at < Self::SETTLES).map(|(name, _)| name.clone());
            let shown = recent.or_else(|| current.as_ref()?.get("ImageFilePath")?.text().map(|path| file_name(Path::new(path))));
            if shown.as_ref() == Some(&name) {
                continue;
            }
            self.world.write(number, &space.1, Self::filled(current.unwrap_or_default(), file));
            self.given.borrow_mut().insert(space, (name.clone(), now));
        }
    }

    /// What a Space has, with another picture that fills it. Whatever belongs to a folder of rotating pictures goes.
    fn filled(options: Dict, file: &Path) -> Dict {
        let rotates = |key: &str| {
            key.contains("Change") || key.contains("Folder") || key.starts_with("New") || key.starts_with("ImageFile") || key == "Random"
        };
        let mut filled: Dict = options.into_iter().filter(|(key, _)| !rotates(key)).collect();
        filled.insert("ImageFilePath".into(), Value::Text(file.to_string_lossy().into_owned()));
        filled.insert("Placement".into(), Value::Text("Crop".into()));
        filled
    }
}

pub(crate) fn file_name(file: &Path) -> String {
    file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

type MainConnection = unsafe extern "C-unwind" fn() -> i32;
type CopySpaces = unsafe extern "C-unwind" fn(i32) -> Option<NonNull<CFArray>>;

/// The Spaces of one display, by UUID.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Desktops {
    /// Also a full-screen app's. None when macOS doesn't say.
    pub front: Option<String>,
    /// Without full-screen apps.
    pub all: Vec<String>,
}

/// Which Space each display has in front, and which are behind it. There is no public way to ask.
pub(crate) struct FrontSpace;

impl FrontSpace {
    const DESKTOP: i64 = 0;
    const FULL_SCREEN: i64 = 4;

    fn calls() -> Option<(MainConnection, CopySpaces)> {
        static CALLS: OnceLock<Option<(MainConnection, CopySpaces)>> = OnceLock::new();
        *CALLS.get_or_init(|| {
            let path = c"/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics";
            let (connection, copy) = (symbol(path, c"CGSMainConnectionID")?, symbol(path, c"CGSCopyManagedDisplaySpaces")?);
            // SAFETY: the signatures these two have had since they exist.
            unsafe {
                Some((
                    std::mem::transmute::<NonNull<c_void>, MainConnection>(connection),
                    std::mem::transmute::<NonNull<c_void>, CopySpaces>(copy),
                ))
            }
        })
    }

    fn all() -> Vec<Dict> {
        let Some((connection, copy)) = Self::calls() else { return Vec::new() };
        // SAFETY: as above. Copy hands over what it returns.
        let spaces = unsafe { copy(connection()).map(|list| CFRetained::from_raw(list)) };
        let list = spaces.and_then(|spaces| {
            let any: &CFType = spaces.as_ref();
            Value::from_object(any.as_ref())
        });
        list.as_ref().and_then(Value::list).unwrap_or_default().iter().filter_map(|entry| entry.dict().cloned()).collect()
    }

    /// The displays that have a full-screen app in front.
    pub fn full_screen(displays: &[DisplayInfo]) -> BTreeSet<String> {
        Self::full_screen_in(&Self::all(), &displays.iter().map(|display| display.id.as_str()).collect::<Vec<_>>())
    }

    fn full_screen_in(spaces: &[Dict], displays: &[&str]) -> BTreeSet<String> {
        let mut found = BTreeSet::new();
        for entry in spaces {
            let Some(display) = entry.get("Display Identifier").and_then(Value::text) else { continue };
            let Some(current) = entry.get("Current Space").and_then(Value::dict) else { continue };
            let Some(id) = Self::number(current) else { continue };
            let known = Self::spaces(entry).find(|space| Self::number(space) == Some(id));
            if Self::kind(known.unwrap_or(current)) != Some(Self::FULL_SCREEN) {
                continue;
            }
            // "Main" stands for every display while they share one set of Spaces.
            if display == "Main" {
                found.extend(displays.iter().map(|id| (*id).to_owned()));
            } else {
                found.insert(display.to_owned());
            }
        }
        found
    }

    /// The UUIDs of a display's desktops that aren't in front, without full-screen apps. The first desktop's can be empty.
    fn behind(spaces: &[Dict], display: &str) -> Vec<String> {
        let Some(entry) = Self::entry(spaces, display) else { return Vec::new() };
        let Some(front) = entry.get("Current Space").and_then(Value::dict).and_then(Self::number) else { return Vec::new() };
        Self::spaces(entry)
            .filter(|space| Self::kind(space) == Some(Self::DESKTOP) && Self::number(space).is_some_and(|id| id != front))
            .filter_map(|space| space.get("uuid")?.text().map(str::to_owned))
            .collect()
    }

    pub fn desktops(display: &str) -> Desktops {
        Self::desktops_in(&Self::all(), display)
    }

    fn desktops_in(spaces: &[Dict], display: &str) -> Desktops {
        let Some(entry) = Self::entry(spaces, display) else { return Desktops::default() };
        let current = entry.get("Current Space").and_then(Value::dict);
        let front = current.and_then(Self::number);
        let uuid = |space: &Dict| space.get("uuid")?.text().map(str::to_owned);
        Desktops {
            front: Self::spaces(entry).find(|space| Self::number(space) == front).or(current).and_then(uuid),
            all: Self::spaces(entry).filter(|space| Self::kind(space) == Some(Self::DESKTOP)).filter_map(uuid).collect(),
        }
    }

    /// "Main" stands for every display while they share one set of Spaces.
    fn entry<'a>(spaces: &'a [Dict], display: &str) -> Option<&'a Dict> {
        let entry = |id: &str| spaces.iter().find(|entry| entry.get("Display Identifier").and_then(Value::text) == Some(id));
        entry(display).or_else(|| entry("Main"))
    }

    fn spaces(entry: &Dict) -> impl Iterator<Item = &Dict> {
        entry.get("Spaces").and_then(Value::list).unwrap_or_default().iter().filter_map(Value::dict)
    }

    fn number(space: &Dict) -> Option<i64> {
        space.get("ManagedSpaceID")?.int()
    }

    fn kind(space: &Dict) -> Option<i64> {
        space.get("type")?.int()
    }
}

/// A function macOS exports without saying so. None when it doesn't any more.
fn symbol(library: &CStr, name: &CStr) -> Option<NonNull<c_void>> {
    // SAFETY: both are C strings, and system frameworks are never unloaded.
    unsafe {
        let library = libc::dlopen(library.as_ptr(), libc::RTLD_LAZY);
        if library.is_null() { None } else { NonNull::new(libc::dlsym(library, name.as_ptr())) }
    }
}

type CopyPicture = unsafe extern "C-unwind" fn(CGDirectDisplayID, i32, &CFString) -> Option<NonNull<CFDictionary>>;
type SetPicture = unsafe extern "C-unwind" fn(CGDirectDisplayID, &CFDictionary, i32, i32, &CFString);

struct Calls {
    copy: CopyPicture,
    set: SetPicture,
}

impl Calls {
    fn find(_: RealMac) -> Option<Self> {
        let path = c"/System/Library/Frameworks/ApplicationServices.framework/Frameworks/HIServices.framework/HIServices";
        let copy = symbol(path, c"DesktopPictureCopyDisplayForSpace")?;
        let set = symbol(path, c"DesktopPictureSetDisplayForSpace")?;
        // SAFETY: found by trying: these are the arguments both take.
        unsafe {
            Some(Self {
                copy: std::mem::transmute::<NonNull<c_void>, CopyPicture>(copy),
                set: std::mem::transmute::<NonNull<c_void>, SetPicture>(set),
            })
        }
    }
}

impl SpaceCalls for Calls {
    fn list(&self) -> Vec<Dict> {
        FrontSpace::all()
    }

    fn read(&self, display: CGDirectDisplayID, space: &str) -> Option<Dict> {
        // SAFETY: a Copy function hands over what it returns.
        let options = unsafe { CFRetained::from_raw((self.copy)(display, 0, &CFString::from_str(space))?) };
        let any: &CFType = options.as_ref();
        Value::from_object(any.as_ref())?.dict().cloned()
    }

    fn write(&self, display: CGDirectDisplayID, space: &str, options: Dict) {
        let options = plist::dict_to(&options);
        // SAFETY: NSDictionary and CFDictionary are the same object.
        unsafe { (self.set)(display, &*(&raw const *options).cast::<CFDictionary>(), 0, 0, &CFString::from_str(space)) };
    }

    fn uptime(&self) -> f64 {
        NSProcessInfo::processInfo().systemUptime()
    }
}

#[cfg(test)]
#[path = "tests/spaces.rs"]
mod tests;

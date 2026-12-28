//! What writing and reading films share: exceptions and errors as values, pixel buffers, times, and staying out of the way.

use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::ptr::{NonNull, null_mut};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

use freshcoat_kit::{PixelSize, Recipe, ShapeKind};
use freshcoat_render::{Bitmap, Cancel, PhotoSource, Quality, WallpaperRenderer};
use objc2::rc::{Retained, autoreleasepool};
use objc2::{exception, runtime::AnyObject};
use objc2_core_foundation::{CFRetained, CFString, CFType};
use objc2_core_media::{CMTime, CMTimeRange};
use objc2_core_video::{
    CVAttachmentMode, CVPixelBuffer, CVPixelBufferCreate, CVPixelBufferGetBaseAddress, CVPixelBufferGetBaseAddressOfPlane,
    CVPixelBufferGetBytesPerRow, CVPixelBufferGetBytesPerRowOfPlane, CVPixelBufferGetHeight, CVPixelBufferGetHeightOfPlane,
    CVPixelBufferGetPlaneCount, CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags,
    CVPixelBufferUnlockBaseAddress, kCVImageBufferColorPrimaries_ITU_R_709_2, kCVImageBufferColorPrimariesKey,
    kCVImageBufferTransferFunction_sRGB, kCVImageBufferTransferFunctionKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2,
    kCVImageBufferYCbCrMatrixKey, kCVPixelBufferHeightKey, kCVPixelBufferIOSurfacePropertiesKey, kCVPixelBufferPixelFormatTypeKey,
    kCVPixelBufferWidthKey,
};
use objc2_foundation::{
    NSArray, NSDictionary, NSError, NSNumber, NSString, NSURL, NSURLVolumeAvailableCapacityForImportantUsageKey,
    NSURLVolumeAvailableCapacityKey,
};
use objc2_video_toolbox::{
    VTPixelTransferSession, VTSessionSetProperty, kVTPixelTransferPropertyKey_DestinationColorPrimaries,
    kVTPixelTransferPropertyKey_DestinationTransferFunction, kVTPixelTransferPropertyKey_DestinationYCbCrMatrix,
};

use crate::FilmError;

/// Runs calls into AVFoundation: an Objective-C exception comes back as an error instead of ending the app. What the calls leave to
/// be released later is released at the end: no thread of Freshcoat does that by itself, and a writer holds 300 MB.
pub fn guarded<T>(work: impl FnOnce() -> T) -> Result<T, FilmError> {
    exception::catch(AssertUnwindSafe(|| autoreleasepool(|_| work()))).map_err(|thrown| {
        FilmError::Failed(thrown.map_or_else(|| "macOS threw nothing.".into(), |thrown| format!("macOS threw {thrown:?}")))
    })
}

/// An error of AVFoundation while writing.
pub fn write_error(error: Option<&NSError>) -> FilmError {
    let Some(error) = error else { return FilmError::Failed("macOS stopped without saying why.".into()) };
    if is_disk_full(error) { FilmError::DiskFull } else { FilmError::Failed(describe(error)) }
}

/// The same while reading: whatever isn't macOS being busy is the file's fault.
pub fn read_error(error: Option<&NSError>) -> FilmError {
    const BUSY: [isize; 4] = [-11800, -11819, -11839, -11847];
    match error {
        Some(error) if is_from(error, "AVFoundationErrorDomain") && BUSY.contains(&error.code()) && deeper(error).is_none() => {
            FilmError::Failed(describe(error))
        }
        _ => FilmError::Unreadable,
    }
}

fn is_disk_full(error: &NSError) -> bool {
    let here = match error.code() {
        -11823 => is_from(error, "AVFoundationErrorDomain"),
        640 => is_from(error, "NSCocoaErrorDomain"),
        28 => is_from(error, "NSPOSIXErrorDomain"),
        -34 => is_from(error, "NSOSStatusErrorDomain"),
        _ => false,
    };
    here || deeper(error).is_some_and(|below| is_disk_full(&below))
}

fn is_from(error: &NSError, domain: &str) -> bool {
    error.domain().to_string() == domain
}

fn deeper(error: &NSError) -> Option<Retained<NSError>> {
    error.userInfo().objectForKey(&NSString::from_str("NSUnderlyingError"))?.downcast::<NSError>().ok()
}

fn describe(error: &NSError) -> String {
    let below = deeper(error).map(|below| format!(", {} {}", below.domain(), below.code())).unwrap_or_default();
    format!("{} ({} {}{below})", error.localizedDescription(), error.domain(), error.code())
}

/// Constants of AVFoundation are missing on a macOS that doesn't know them.
pub fn named<T: ?Sized>(constant: Option<&'static T>) -> Result<&'static T, FilmError> {
    constant.ok_or_else(|| FilmError::Failed("This macOS can't write HEVC.".into()))
}

pub fn url(file: &Path) -> Result<Retained<NSURL>, FilmError> {
    NSURL::from_file_path(file).ok_or_else(|| FilmError::Failed(format!("Not a file path: {}", file.display())))
}

pub type Settings = Retained<NSDictionary<NSString, AnyObject>>;

pub fn settings(entries: &[(&NSString, &AnyObject)]) -> Settings {
    let (keys, values): (Vec<&NSString>, Vec<&AnyObject>) = entries.iter().copied().unzip();
    NSDictionary::from_slices(&keys, &values)
}

pub fn ns(text: &CFString) -> &NSString {
    // SAFETY: CFString and NSString are the same object.
    unsafe { &*(&raw const *text).cast() }
}

/// Frames of this kind, in memory the encoder and the screen can use as it is.
pub fn sized_settings(format: u32, size: PixelSize) -> Settings {
    let number = |value: u32| NSNumber::new_u32(value);
    // SAFETY: constants of CoreVideo.
    unsafe {
        settings(&[
            (ns(kCVPixelBufferPixelFormatTypeKey), &number(format)),
            (ns(kCVPixelBufferWidthKey), &number(size.width)),
            (ns(kCVPixelBufferHeightKey), &number(size.height)),
            (ns(kCVPixelBufferIOSurfacePropertiesKey), &settings(&[])),
        ])
    }
}

pub fn time(value: i64, scale: i32) -> CMTime {
    // SAFETY: only fills in a struct.
    unsafe { CMTime::new(value, scale) }
}

pub fn seconds(time: CMTime) -> f64 {
    // SAFETY: only calculates. NaN when it isn't a time.
    unsafe { time.seconds() }
}

pub fn range(start: CMTime, duration: CMTime) -> CMTimeRange {
    CMTimeRange { start, duration }
}

/// Something of AVFoundation handed to another thread.
pub struct Passed<T>(T);

// SAFETY: only used for asset readers and writers, their outputs and inputs, and decoded frames, each of which one thread uses at a
// time. That goes for `cancelReading`, too: Apple forbids it while another thread waits for a frame.
unsafe impl<T> Send for Passed<T> {}

impl<T> Passed<T> {
    pub fn new(what: T) -> Self {
        Self(what)
    }

    pub fn get(self) -> T {
        self.0
    }
}

// Pixels --------------------------------------------------------------------------------------------------------

pub const BGRA: u32 = u32::from_be_bytes(*b"BGRA");
/// Ten bits, two planes, 4:2:0, video range.
pub const TEN_BIT: u32 = u32::from_be_bytes(*b"x420");

pub type Buffer = CFRetained<CVPixelBuffer>;

pub fn made(what: i32, buffer: *mut CVPixelBuffer) -> Result<Buffer, FilmError> {
    match NonNull::new(buffer) {
        // SAFETY: CoreVideo's create functions hand over one reference.
        Some(buffer) if what == 0 => Ok(unsafe { CFRetained::from_raw(buffer) }),
        _ => Err(FilmError::Failed(format!("There is no room for a frame (CoreVideo {what})."))),
    }
}

/// BT.709 with the curve of sRGB, as every picture of Freshcoat.
pub fn tag(buffer: &CVPixelBuffer) {
    // SAFETY: constants of CoreVideo, and the values each key asks for.
    unsafe {
        let tags = [
            (kCVImageBufferColorPrimariesKey, kCVImageBufferColorPrimaries_ITU_R_709_2),
            (kCVImageBufferTransferFunctionKey, kCVImageBufferTransferFunction_sRGB),
            (kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2),
        ];
        for (key, value) in tags {
            buffer.set_attachment(key, AsRef::<CFType>::as_ref(value), CVAttachmentMode::ShouldPropagate);
        }
    }
}

/// One plane of a frame in memory: its bytes, row by row with whatever stands behind each row.
pub struct Plane<'a> {
    pub bytes: &'a mut [u8],
    pub stride: usize,
}

/// Lets `work` at the pixels. One plane for BGRA, two for 4:2:0.
pub fn pixels<T>(buffer: &CVPixelBuffer, writes: bool, work: impl FnOnce(&mut [Plane]) -> T) -> Result<T, FilmError> {
    struct Locked<'a>(&'a CVPixelBuffer, CVPixelBufferLockFlags);
    impl Drop for Locked<'_> {
        fn drop(&mut self) {
            // SAFETY: locked with the same flags.
            unsafe { CVPixelBufferUnlockBaseAddress(self.0, self.1) };
        }
    }
    let flags = if writes { CVPixelBufferLockFlags(0) } else { CVPixelBufferLockFlags::ReadOnly };
    // SAFETY: unlocked again below.
    let locked = unsafe { CVPixelBufferLockBaseAddress(buffer, flags) };
    if locked != 0 {
        return Err(FilmError::Failed(format!("A frame couldn't be opened (CoreVideo {locked}).")));
    }
    let _locked = Locked(buffer, flags);
    let places: Vec<(*mut u8, usize, usize)> = match CVPixelBufferGetPlaneCount(buffer) {
        0 => vec![(CVPixelBufferGetBaseAddress(buffer).cast(), CVPixelBufferGetBytesPerRow(buffer), CVPixelBufferGetHeight(buffer))],
        count => (0..count)
            .map(|index| {
                let start = CVPixelBufferGetBaseAddressOfPlane(buffer, index).cast();
                (start, CVPixelBufferGetBytesPerRowOfPlane(buffer, index), CVPixelBufferGetHeightOfPlane(buffer, index))
            })
            .collect(),
    };
    if places.iter().any(|(start, ..)| start.is_null()) {
        return Err(FilmError::Failed("A frame has no pixels.".into()));
    }
    // SAFETY: CoreVideo's own numbers, planes don't overlap, and the lock holds until `work` is done.
    let mut planes: Vec<Plane> = places
        .into_iter()
        .map(|(start, stride, rows)| Plane { bytes: unsafe { std::slice::from_raw_parts_mut(start, stride * rows) }, stride })
        .collect();
    Ok(work(&mut planes))
}

/// Copies a picture into a BGRA frame of the same size.
pub fn fill(buffer: &CVPixelBuffer, picture: &Bitmap) -> Result<(), FilmError> {
    let row = picture.width * 4;
    pixels(buffer, true, |planes| {
        for (to, from) in planes[0].bytes.chunks_mut(planes[0].stride).zip(picture.bgra.chunks_exact(row)) {
            to[..row].copy_from_slice(from);
        }
    })
}

/// Turns frames of any colours and any layout into sRGB. HDR becomes what macOS's own stills of such a video look like.
pub struct Converter(CFRetained<VTPixelTransferSession>);

impl Converter {
    pub fn new() -> Result<Self, FilmError> {
        guarded(|| {
            let mut session = null_mut();
            // SAFETY: hands over one reference.
            let status = unsafe { VTPixelTransferSession::create(None, NonNull::from(&mut session)) };
            // SAFETY: as above.
            let made = NonNull::new(session).map(|session| Self(unsafe { CFRetained::from_raw(session) }));
            let made = made.ok_or_else(|| no_conversion(status))?;
            // SAFETY: constants, and the values each key asks for.
            unsafe {
                for (key, value) in [
                    (kVTPixelTransferPropertyKey_DestinationColorPrimaries, kCVImageBufferColorPrimaries_ITU_R_709_2),
                    (kVTPixelTransferPropertyKey_DestinationTransferFunction, kCVImageBufferTransferFunction_sRGB),
                    (kVTPixelTransferPropertyKey_DestinationYCbCrMatrix, kCVImageBufferYCbCrMatrix_ITU_R_709_2),
                ] {
                    let status = VTSessionSetProperty(&made.0, key, Some(value));
                    if status != 0 {
                        return Err(no_conversion(status));
                    }
                }
            }
            Ok(made)
        })?
    }

    pub fn convert(&self, from: &CVPixelBuffer, to: &CVPixelBuffer) -> Result<(), FilmError> {
        // SAFETY: both frames live.
        match guarded(|| unsafe { self.0.transfer_image(from, to) })? {
            0 => {
                tag(to);
                Ok(())
            }
            status => Err(no_conversion(status)),
        }
    }

    /// The frame as a picture.
    pub fn picture(&self, from: &CVPixelBuffer) -> Result<Bitmap, FilmError> {
        let (width, height) = (CVPixelBufferGetWidth(from), CVPixelBufferGetHeight(from));
        let flat = guarded(|| {
            let mut flat = null_mut();
            let wants = sized_settings(BGRA, PixelSize::new(width as u32, height as u32));
            // SAFETY: a dictionary is a dictionary, and `flat` takes the frame.
            let status = unsafe { CVPixelBufferCreate(None, width, height, BGRA, Some(cf(&wants)), NonNull::from(&mut flat)) };
            made(status, flat)
        })??;
        self.convert(from, &flat)?;
        let mut bgra = vec![255_u8; width * height * 4];
        pixels(&flat, false, |planes| {
            for (to, from) in bgra.chunks_exact_mut(width * 4).zip(planes[0].bytes.chunks(planes[0].stride)) {
                to.copy_from_slice(&from[..width * 4]);
            }
        })?;
        bgra.iter_mut().skip(3).step_by(4).for_each(|alpha| *alpha = 255);
        srgb(width, height, bgra)
    }
}

impl Drop for Converter {
    fn drop(&mut self) {
        // SAFETY: nobody uses it any more.
        let _ = guarded(|| unsafe { self.0.invalidate() });
    }
}

fn no_conversion(status: i32) -> FilmError {
    FilmError::Failed(format!("A frame's colours couldn't be converted (VideoToolbox {status})."))
}

pub fn cf(settings: &Settings) -> &objc2_core_foundation::CFDictionary {
    // SAFETY: CFDictionary and NSDictionary are the same object.
    unsafe { &*(&raw const **settings).cast() }
}

/// Only `freshcoat-render` can make a `Bitmap`, so this takes the smallest one it draws and swaps its pixels.
pub fn srgb(width: usize, height: usize, bgra: Vec<u8>) -> Result<Bitmap, FilmError> {
    struct Nowhere;
    impl PhotoSource for Nowhere {
        fn file(&self, _: &freshcoat_kit::PhotoBaseSource) -> Option<std::path::PathBuf> {
            None
        }
    }
    static BLANK: Mutex<Option<Bitmap>> = Mutex::new(None);
    let mut blank = BLANK.lock().unwrap_or_else(PoisonError::into_inner);
    let mut picture = match &*blank {
        Some(there) => there.clone(),
        None => {
            let any = Recipe::shaped(ShapeKind::Arch, [], []);
            let one = PixelSize::new(1, 1);
            blank.insert(WallpaperRenderer::shared().image(&any, one, Quality::Draft, &Nowhere, &Cancel::new())?).clone()
        }
    };
    (picture.width, picture.height, picture.bgra) = (width, height, bgra.into());
    Ok(picture)
}

// Staying out of the way ----------------------------------------------------------------------------------------

/// Only one film is made at a time in the whole app. The others wait here.
pub struct Turn;

static BUSY: Mutex<bool> = Mutex::new(false);
static FREE: Condvar = Condvar::new();

impl Turn {
    pub fn wait(cancel: &Cancel) -> Result<Self, FilmError> {
        let mut busy = BUSY.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            check(cancel)?;
            if !*busy {
                *busy = true;
                return Ok(Self);
            }
            busy = FREE.wait_timeout(busy, Duration::from_millis(50)).unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        *BUSY.lock().unwrap_or_else(PoisonError::into_inner) = false;
        FREE.notify_one();
    }
}

/// While it lives, this thread's work gives way to everything the user does.
pub struct Quiet(u32);

/// Not background (0x09): there a loop takes nearly twice as long, on a busy Mac three times, and gets in the way no less.
const UTILITY: u32 = 0x11;
const DEFAULT: u32 = 0x15;

unsafe extern "C" {
    fn qos_class_self() -> u32;
    fn pthread_set_qos_class_self_np(class: u32, priority: i32) -> i32;
}

impl Quiet {
    pub fn new() -> Self {
        // SAFETY: both only concern this thread.
        unsafe {
            let before = qos_class_self();
            pthread_set_qos_class_self_np(UTILITY, 0);
            Self(if before == 0 { DEFAULT } else { before })
        }
    }
}

impl Drop for Quiet {
    fn drop(&mut self) {
        // SAFETY: as above.
        unsafe { pthread_set_qos_class_self_np(self.0, 0) };
    }
}

pub fn check(cancel: &Cancel) -> Result<(), FilmError> {
    if cancel.is_cancelled() { Err(FilmError::Cancelled) } else { Ok(()) }
}

/// Bytes on the disk that holds `folder`.
pub struct Room {
    /// Empty at this moment.
    pub empty: u64,
    /// With everything macOS would clear away for a new file. This is the number Finder shows.
    pub available: u64,
}

impl Room {
    /// Nil when macOS doesn't say.
    pub fn at(folder: &Path) -> Option<Self> {
        guarded(|| {
            // SAFETY: constants of Foundation.
            let (empty, available) = unsafe { (NSURLVolumeAvailableCapacityKey, NSURLVolumeAvailableCapacityForImportantUsageKey) };
            let values = url(folder).ok()?.resourceValuesForKeys_error(&NSArray::from_slice(&[empty, available])).ok()?;
            let number = |key| Some(values.objectForKey(key)?.downcast_ref::<NSNumber>()?.as_u64());
            let empty = number(empty)?;
            Some(Self { empty, available: number(available).unwrap_or(0).max(empty) })
        })
        .ok()?
    }
}

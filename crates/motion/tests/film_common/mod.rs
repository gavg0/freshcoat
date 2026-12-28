//! For tests and examples: pictures of any pixels, and reading films back frame by frame.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use freshcoat_kit::{PhotoBaseSource, PixelSize, Recipe, ShapeKind};
use freshcoat_render::{Bitmap, Cancel, PhotoSource, Quality, WallpaperRenderer};
use objc2::{rc::autoreleasepool, runtime::AnyObject};
use objc2_av_foundation::{AVAssetReader, AVAssetReaderStatus, AVAssetReaderTrackOutput, AVMediaTypeVideo, AVURLAsset};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapContextCreateImage, CGColorSpace, CGContext, CGImageAlphaInfo, CGImageByteOrderInfo, kCGColorSpaceSRGB,
};
use objc2_core_video::{
    CVAttachmentMode, CVImageBufferCreateColorSpaceFromAttachments, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow,
    CVPixelBufferGetHeight, CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
    kCVPixelBufferPixelFormatTypeKey,
};
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};

/// A folder of its own under `target/live`, gone at the end.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/live").join(name);
        std::fs::create_dir_all(&folder).expect("a folder for the test");
        Self(folder.canonicalize().expect("just made"))
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<_> =
            std::fs::read_dir(&self.0).expect("a folder").flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub struct NoPhotos;

impl PhotoSource for NoPhotos {
    fn file(&self, _: &PhotoBaseSource) -> Option<PathBuf> {
        None
    }
}

/// A picture with these colours: red, green, blue at x, y.
pub fn picture(size: PixelSize, color: impl Fn(u32, u32) -> [u8; 3]) -> Bitmap {
    let any = Recipe::shaped(ShapeKind::Arch, [], []);
    let one = PixelSize::new(1, 1);
    let mut picture = WallpaperRenderer::shared().image(&any, one, Quality::Draft, &NoPhotos, &Cancel::new()).expect("a pixel");
    let mut bytes = Vec::with_capacity(size.width as usize * size.height as usize * 4);
    for y in 0..size.height {
        for x in 0..size.width {
            let [red, green, blue] = color(x, y);
            bytes.extend([blue, green, red, 255]);
        }
    }
    (picture.width, picture.height, picture.bgra) = (size.width as usize, size.height as usize, bytes.into());
    picture
}

/// One frame read back: BGRA without padding.
pub struct Frame {
    pub index: usize,
    pub seconds: f64,
    pub width: usize,
    pub height: usize,
    pub bgra: Vec<u8>,
    /// The colours macOS takes the pixels for.
    pub space: CFRetained<CGColorSpace>,
}

impl Frame {
    /// The pixels as an sRGB display gets them, turned by ColorSync.
    pub fn on_screen(&self) -> Vec<u8> {
        let layout = CGImageAlphaInfo::NoneSkipFirst.0 | CGImageByteOrderInfo::Order32Little.0;
        let context = |bytes: &mut Vec<u8>, space: &CGColorSpace| {
            // SAFETY: the bytes hold every row and outlive the context.
            unsafe {
                CGBitmapContextCreate(bytes.as_mut_ptr().cast(), self.width, self.height, 8, self.width * 4, Some(space), layout)
                    .expect("a context")
            }
        };
        let (mut from, mut to) = (self.bgra.clone(), self.bgra.clone());
        // SAFETY: a constant of CoreGraphics.
        let srgb = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB })).expect("sRGB");
        let image = CGBitmapContextCreateImage(Some(&context(&mut from, &self.space))).expect("a picture");
        let all = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(self.width as f64, self.height as f64));
        CGContext::draw_image(Some(&context(&mut to, &srgb)), all, Some(&image));
        to.iter_mut().skip(3).step_by(4).for_each(|alpha| *alpha = 255);
        to
    }

    /// Red, green, blue around the middle of a share of the picture.
    pub fn color(&self, across: f64, down: f64) -> [f64; 3] {
        let (x, y) = ((across * self.width as f64) as usize, (down * self.height as f64) as usize);
        let mut sum = [0.0; 3];
        let mut count = 0.0;
        for y in y.saturating_sub(3)..(y + 4).min(self.height) {
            for x in x.saturating_sub(3)..(x + 4).min(self.width) {
                let at = (y * self.width + x) * 4;
                (0..3).for_each(|channel| sum[channel] += f64::from(self.bgra[at + 2 - channel]));
                count += 1.0;
            }
        }
        sum.map(|channel| channel / count)
    }
}

/// Every frame of a file in turn, as the lock screen decodes it, until `look` says no.
pub fn read(file: &Path, look: impl FnMut(Frame) -> bool) {
    autoreleasepool(|_| read_all(file, look));
}

fn read_all(file: &Path, mut look: impl FnMut(Frame) -> bool) {
    let url = NSURL::from_file_path(file).expect("a path");
    // SAFETY: a plain reader of a file, all on this thread.
    unsafe {
        let asset = AVURLAsset::URLAssetWithURL_options(&url, None);
        #[allow(deprecated)]
        let track = asset.tracksWithMediaType(AVMediaTypeVideo.expect("video")).firstObject().expect("a video track");
        let format = NSNumber::new_u32(u32::from_be_bytes(*b"BGRA"));
        let key: &NSString = &*(&raw const *kCVPixelBufferPixelFormatTypeKey).cast();
        let settings = NSDictionary::from_slices(&[key], &[&**format as &AnyObject]);
        let output = AVAssetReaderTrackOutput::assetReaderTrackOutputWithTrack_outputSettings(&track, Some(&settings));
        let reader = AVAssetReader::assetReaderWithAsset_error(&asset).expect("a reader");
        reader.addOutput(&output);
        assert!(reader.startReading(), "{:?}", reader.error());
        let mut index = 0;
        while autoreleasepool(|_| {
            let Some(sample) = output.copyNextSampleBuffer() else { return false };
            let Some(image) = sample.image_buffer() else { return true };
            let (width, height) = (CVPixelBufferGetWidth(&image), CVPixelBufferGetHeight(&image));
            CVPixelBufferLockBaseAddress(&image, CVPixelBufferLockFlags::ReadOnly);
            let (start, stride) = (CVPixelBufferGetBaseAddress(&image).cast::<u8>(), CVPixelBufferGetBytesPerRow(&image));
            let mut bgra = Vec::with_capacity(width * height * 4);
            (0..height).for_each(|row| bgra.extend_from_slice(std::slice::from_raw_parts(start.add(row * stride), width * 4)));
            CVPixelBufferUnlockBaseAddress(&image, CVPixelBufferLockFlags::ReadOnly);
            let space = image
                .attachments(CVAttachmentMode::ShouldPropagate)
                .and_then(|tags| CVImageBufferCreateColorSpaceFromAttachments(&tags))
                .expect("a colour space");
            let seconds = sample.presentation_time_stamp().seconds();
            index += 1;
            look(Frame { index: index - 1, seconds, width, height, bgra, space })
        }) {}
        assert_ne!(reader.status(), AVAssetReaderStatus::Failed, "{:?}", reader.error());
        reader.cancelReading();
    }
}

/// How far two pictures are apart: on average, and the worst.
pub fn apart(one: &[u8], two: &[u8]) -> (f64, u8) {
    assert_eq!(one.len(), two.len());
    let (mut sum, mut worst) = (0_u64, 0);
    for (one, two) in one.iter().zip(two) {
        let apart = one.abs_diff(*two);
        sum += u64::from(apart);
        worst = worst.max(apart);
    }
    // The fourth byte is the same everywhere.
    (sum as f64 / (one.len() as f64 * 0.75), worst)
}

/// The same for what one sees from a step back: averages of 16 x 16 pixels. Grain that is drawn anew counts for nothing here, a
/// picture that gets lighter or loses a soft edge does.
pub fn apart_softly(one: &[u8], two: &[u8], width: usize) -> (f64, f64) {
    let averages = |bytes: &[u8]| {
        let (columns, rows) = (width / 16, bytes.len() / width / 4 / 16);
        let mut sums = vec![[0_u32; 3]; columns * rows];
        for (index, pixel) in bytes.as_chunks::<4>().0.iter().enumerate() {
            let (column, row) = (index % width / 16, index / width / 16);
            if column < columns && row < rows {
                (0..3).for_each(|channel| sums[row * columns + column][channel] += u32::from(pixel[channel]));
            }
        }
        sums
    };
    let (one, two) = (averages(one), averages(two));
    let apart = one.iter().flatten().zip(two.iter().flatten()).map(|(one, two)| f64::from(one.abs_diff(*two)) / 256.0);
    (apart.clone().sum::<f64>() / (one.len() * 3) as f64, apart.fold(0.0, f64::max))
}

/// The most memory this process ever took, in MB, as Activity Monitor counts it.
pub fn most_memory() -> f64 {
    // rusage_info_v4: 16 bytes of id, then numbers. ri_lifetime_max_phys_footprint is the 29th.
    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut u64) -> i32;
    }
    let mut info = [0_u64; 64];
    // SAFETY: more room than any version of the struct needs.
    let status = unsafe { proc_pid_rusage(std::process::id() as i32, 4, info.as_mut_ptr()) };
    assert_eq!(status, 0);
    info[2 + 28] as f64 / 1_048_576.0
}

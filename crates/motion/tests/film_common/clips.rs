//! Makes video files as cameras, phones and screen recorders do.

use std::ffi::c_void;
use std::path::Path;
use std::ptr::{NonNull, null, null_mut};
use std::time::Duration;

use freshcoat_kit::PixelSize;
use objc2::{rc::autoreleasepool, runtime::AnyObject};
use objc2_av_foundation::*;
use objc2_core_foundation::{CFRetained, CFString, CGAffineTransform};
use objc2_core_media::{CMBlockBuffer, CMFormatDescription, CMSampleBuffer, CMTime};
use objc2_core_video::*;
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};

#[derive(Clone, Copy, PartialEq)]
pub enum Light {
    Standard,
    Hlg,
    Pq,
}

pub struct Clip {
    pub is_hevc: bool,
    /// As the file holds it, before any turning.
    pub size: PixelSize,
    /// When each frame comes, in seconds, and when the last one ends.
    pub times: Vec<f64>,
    pub end: f64,
    pub turn: CGAffineTransform,
    pub has_sound: bool,
    pub light: Light,
}

pub const STRAIGHT: CGAffineTransform = CGAffineTransform { a: 1.0, b: 0.0, c: 0.0, d: 1.0, tx: 0.0, ty: 0.0 };
const CLOCK: i32 = 60_000;

impl Clip {
    pub fn new(rate: f64, seconds: f64) -> Self {
        let count = (rate * seconds).round() as usize;
        Self {
            is_hevc: false,
            size: PixelSize::new(320, 192),
            times: (0..count).map(|index| index as f64 / rate).collect(),
            end: seconds,
            turn: STRAIGHT,
            has_sound: false,
            light: Light::Standard,
        }
    }

    /// The grey of the middle bar in this frame.
    pub fn grey(index: usize) -> u8 {
        (30 + index % 40 * 5) as u8
    }

    /// Red, green, blue, white in the corners, a grey that counts the frames across the middle.
    pub fn color(&self, index: usize, across: f64, down: f64) -> [u8; 3] {
        match (across < 0.5, down) {
            (_, 0.35..0.65) => [Self::grey(index); 3],
            (true, ..0.5) => [200, 40, 40],
            (false, ..0.5) => [40, 180, 60],
            (true, _) => [40, 60, 200],
            (false, _) => [220, 220, 220],
        }
    }

    pub fn write(&self, to: &Path) {
        let _ = std::fs::remove_file(to);
        let PixelSize { width, height } = self.size;
        let number = |value: u32| NSNumber::new_u32(value);
        // SAFETY: AVFoundation as documented, all on this thread; every buffer lives until it is appended.
        unsafe {
            let (primaries, transfer, matrix) = match self.light {
                Light::Standard => (AVVideoColorPrimaries_ITU_R_709_2, AVVideoTransferFunction_ITU_R_709_2, AVVideoYCbCrMatrix_ITU_R_709_2),
                Light::Hlg => (AVVideoColorPrimaries_ITU_R_2020, AVVideoTransferFunction_ITU_R_2100_HLG, AVVideoYCbCrMatrix_ITU_R_2020),
                Light::Pq => (AVVideoColorPrimaries_ITU_R_2020, AVVideoTransferFunction_SMPTE_ST_2084_PQ, AVVideoYCbCrMatrix_ITU_R_2020),
            };
            let (primaries, transfer, matrix) = (primaries.unwrap(), transfer.unwrap(), matrix.unwrap());
            let colors = dictionary(&[
                (AVVideoColorPrimariesKey.unwrap(), primaries),
                (AVVideoTransferFunctionKey.unwrap(), transfer),
                (AVVideoYCbCrMatrixKey.unwrap(), matrix),
            ]);
            let is_hdr = self.light != Light::Standard;
            let bits = number(width * height * 30 / 4 + 400_000);
            let mut compression = vec![(AVVideoAverageBitRateKey.unwrap(), &**bits as &AnyObject)];
            let main10 = NSString::from_str("HEVC_Main10_AutoLevel");
            if is_hdr {
                compression.push((AVVideoProfileLevelKey.unwrap(), &main10));
            }
            let settings = dictionary(&[
                (AVVideoCodecKey.unwrap(), if self.is_hevc { AVVideoCodecTypeHEVC.unwrap() } else { AVVideoCodecTypeH264.unwrap() }),
                (AVVideoWidthKey.unwrap(), &number(width)),
                (AVVideoHeightKey.unwrap(), &number(height)),
                (AVVideoColorPropertiesKey.unwrap(), &colors),
                (AVVideoCompressionPropertiesKey.unwrap(), &dictionary(&compression)),
            ]);
            let url = NSURL::from_file_path(to).expect("a path");
            let writer = AVAssetWriter::assetWriterWithURL_fileType_error(&url, AVFileTypeQuickTimeMovie.unwrap()).expect("a writer");
            let input = AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(AVMediaTypeVideo.unwrap(), Some(&settings));
            input.setTransform(self.turn);
            input.setMediaTimeScale(CLOCK);
            let format = u32::from_be_bytes(if is_hdr { *b"x420" } else { *b"BGRA" });
            let nothing = dictionary(&[]);
            let wants = dictionary(&[
                (ns(kCVPixelBufferPixelFormatTypeKey), &number(format)),
                (ns(kCVPixelBufferWidthKey), &number(width)),
                (ns(kCVPixelBufferHeightKey), &number(height)),
                (ns(kCVPixelBufferIOSurfacePropertiesKey), &nothing),
            ]);
            let adaptor =
                AVAssetWriterInputPixelBufferAdaptor::assetWriterInputPixelBufferAdaptorWithAssetWriterInput_sourcePixelBufferAttributes(
                    &input,
                    Some(&wants),
                );
            writer.addInput(&input);
            let sound = self.has_sound.then(|| {
                let sound = AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings_sourceFormatHint(
                    AVMediaTypeAudio.unwrap(),
                    None,
                    Some(&sound_format()),
                );
                writer.addInput(&sound);
                sound
            });
            assert!(writer.startWriting(), "{:?}", writer.error());
            writer.startSessionAtSourceTime(CMTime::new(0, CLOCK));
            if let Some(sound) = &sound {
                assert!(sound.appendSampleBuffer(&noise(self.end)), "{:?}", writer.error());
                sound.markAsFinished();
            }
            for (index, seconds) in self.times.iter().enumerate() {
                while !input.isReadyForMoreMediaData() {
                    assert_eq!(writer.status(), AVAssetWriterStatus::Writing, "{:?}", writer.error());
                    std::thread::sleep(Duration::from_millis(1));
                }
                autoreleasepool(|_| {
                    let mut buffer = null_mut();
                    CVPixelBufferPool::create_pixel_buffer(None, &adaptor.pixelBufferPool().expect("a pool"), NonNull::from(&mut buffer));
                    let buffer: CFRetained<CVPixelBuffer> = CFRetained::from_raw(NonNull::new(buffer).expect("a frame"));
                    self.draw(&buffer, index);
                    for (key, value) in [
                        (kCVImageBufferColorPrimariesKey, primaries),
                        (kCVImageBufferTransferFunctionKey, transfer),
                        (kCVImageBufferYCbCrMatrixKey, matrix),
                    ] {
                        buffer.set_attachment(key, &*(&raw const *value).cast::<CFString>(), CVAttachmentMode::ShouldPropagate);
                    }
                    let at = CMTime::new((seconds * f64::from(CLOCK)).round() as i64, CLOCK);
                    assert!(adaptor.appendPixelBuffer_withPresentationTime(&buffer, at), "{:?}", writer.error());
                });
            }
            input.markAsFinished();
            writer.endSessionAtSourceTime(CMTime::new((self.end * f64::from(CLOCK)).round() as i64, CLOCK));
            #[allow(deprecated)]
            let is_done = writer.finishWriting();
            assert!(is_done, "{:?}", writer.error());
        }
    }

    unsafe fn draw(&self, buffer: &CVPixelBuffer, index: usize) {
        let PixelSize { width, height } = self.size;
        // SAFETY: inside the planes CoreVideo describes.
        unsafe {
            CVPixelBufferLockBaseAddress(buffer, CVPixelBufferLockFlags(0));
            if self.light == Light::Standard {
                let (start, stride) = (CVPixelBufferGetBaseAddress(buffer).cast::<u8>(), CVPixelBufferGetBytesPerRow(buffer));
                for y in 0..height {
                    let row = std::slice::from_raw_parts_mut(start.add(y as usize * stride), width as usize * 4);
                    for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        let share = |at: f64, all: u32| (at + 0.5) / f64::from(all);
                        let [red, green, blue] = self.color(index, share(x as f64, width), share(f64::from(y), height));
                        *pixel = [blue, green, red, 255];
                    }
                }
            } else {
                // Steps of grey from 0 to 1 of the signal, left to right, the same in every frame.
                for plane in 0..2 {
                    let start = CVPixelBufferGetBaseAddressOfPlane(buffer, plane).cast::<u8>();
                    let stride = CVPixelBufferGetBytesPerRowOfPlane(buffer, plane);
                    for y in 0..CVPixelBufferGetHeightOfPlane(buffer, plane) {
                        let row = std::slice::from_raw_parts_mut(start.add(y * stride).cast::<u16>(), width as usize);
                        for (x, value) in row.iter_mut().enumerate() {
                            let step = (x * 8 / width as usize) as f64 / 7.0;
                            *value = if plane == 0 { ((64.0 + 876.0 * step).round() as u16) << 6 } else { 512 << 6 };
                        }
                    }
                }
            }
            CVPixelBufferUnlockBaseAddress(buffer, CVPixelBufferLockFlags(0));
        }
    }
}

pub fn ns(text: &CFString) -> &NSString {
    // SAFETY: the same object.
    unsafe { &*(&raw const *text).cast() }
}

fn dictionary(entries: &[(&NSString, &AnyObject)]) -> objc2::rc::Retained<NSDictionary<NSString, AnyObject>> {
    let (keys, values): (Vec<_>, Vec<_>) = entries.iter().copied().unzip();
    NSDictionary::from_slices(&keys, &values)
}

/// `AudioStreamBasicDescription`: 44.1 kHz, one channel, 16 bits.
#[repr(C)]
struct SoundFormat(f64, u32, u32, u32, u32, u32, u32, u32, u32);

unsafe extern "C-unwind" {
    fn CMAudioFormatDescriptionCreate(
        allocator: *const c_void,
        about: *const SoundFormat,
        layout_size: usize,
        layout: *const c_void,
        cookie_size: usize,
        cookie: *const c_void,
        extensions: *const c_void,
        out: *mut *mut CMFormatDescription,
    ) -> i32;
    fn CMAudioSampleBufferCreateReadyWithPacketDescriptions(
        allocator: *const c_void,
        data: &CMBlockBuffer,
        format: &CMFormatDescription,
        count: isize,
        at: CMTime,
        packets: *const c_void,
        out: *mut *mut CMSampleBuffer,
    ) -> i32;
}

fn sound_format() -> CFRetained<CMFormatDescription> {
    let about = SoundFormat(44_100.0, u32::from_be_bytes(*b"lpcm"), 4 | 8, 2, 1, 2, 1, 16, 0);
    let mut format = null_mut();
    // SAFETY: a complete description, and `format` takes one reference.
    unsafe {
        assert_eq!(CMAudioFormatDescriptionCreate(null(), &about, 0, null(), 0, null(), null(), &mut format), 0);
        CFRetained::from_raw(NonNull::new(format).expect("a format"))
    }
}

fn noise(seconds: f64) -> CFRetained<CMSampleBuffer> {
    let count = (seconds * 44_100.0) as usize;
    let mut samples: Vec<i16> = (0..count).map(|index| ((index * 7919) % 4000) as i16 - 2000).collect();
    let (mut block, mut sample) = (null_mut(), null_mut());
    // SAFETY: CoreMedia makes its own memory and copies the samples into it.
    unsafe {
        let status =
            CMBlockBuffer::create_with_memory_block(None, null_mut(), count * 2, None, null(), 0, count * 2, 1, NonNull::from(&mut block));
        assert_eq!(status, 0);
        let block = CFRetained::from_raw(NonNull::new(block).expect("a block"));
        let start = NonNull::new(samples.as_mut_ptr().cast()).expect("samples");
        assert_eq!(CMBlockBuffer::replace_data_bytes(start, &block, 0, count * 2), 0);
        let (format, at) = (sound_format(), CMTime::new(0, 44_100));
        assert_eq!(
            CMAudioSampleBufferCreateReadyWithPacketDescriptions(null(), &block, &format, count as isize, at, null(), &mut sample),
            0
        );
        CFRetained::from_raw(NonNull::new(sample).expect("a sample"))
    }
}

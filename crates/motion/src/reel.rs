//! Plays one of Freshcoat's loops a frame at a time, for a picture that moves inside the app.
//!
//! It looks after itself and shares next to nothing with the code that makes films: whoever plays a loop has one that is finished.
//! A damaged file can make macOS hang for good, so all of it happens on a thread of its own that can be left behind.

use std::ops::Range;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel};
use std::time::{Duration, Instant};

use freshcoat_kit::{PixelSize, Rect};
use freshcoat_render::{Cancel, Drawn};
use objc2::rc::{Retained, autoreleasepool};
use objc2::{exception, runtime::AnyObject};
use objc2_av_foundation::{
    AVAssetReader, AVAssetReaderStatus, AVAssetReaderTrackOutput, AVAssetTrack, AVMediaTypeVideo, AVURLAsset,
    AVURLAssetPreferPreciseDurationAndTimingKey, NSValueAVFoundationExtensions,
};
use objc2_core_foundation::{CFRetained, CFString};
use objc2_core_media::{CMTime, CMTimeRange};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow, CVPixelBufferGetHeight, CVPixelBufferGetWidth,
    CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress, kCVPixelBufferHeightKey,
    kCVPixelBufferPixelFormatTypeKey, kCVPixelBufferWidthKey,
};
use objc2_foundation::{NSArray, NSDictionary, NSError, NSNumber, NSString, NSURL, NSValue};

use crate::FilmError;

/// How finely times are counted, in parts of a second. Every pace a loop can have fits.
const CLOCK: i32 = 120_000;
/// A jump this far ahead opens the file there instead of decoding everything on the way. Loops have a key frame every second.
const FAR: f64 = 1.5;

/// How long macOS may think about the file or a frame. Counted while the Mac is awake.
const PATIENCE: Duration = Duration::from_secs(20);

/// A loop that is being played. Everything here blocks, but never for longer than `PATIENCE`.
pub struct Reel {
    size: PixelSize,
    seconds: f64,
    rate: f64,
    asks: Sender<Ask>,
    work: Arc<Work>,
    cancel: Cancel,
}

struct Ask {
    at: f64,
    size: PixelSize,
    part: Rect,
    answer: SyncSender<Result<Option<Drawn>, FilmError>>,
}

/// Whether anybody still wants the frames. Only tells the thread that decodes: nobody else may stop its reader, and one that hangs
/// is left behind with it.
#[derive(Default)]
struct Work(AtomicBool);

impl Work {
    fn is_over(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    fn end(&self) {
        self.0.store(true, Ordering::Release);
    }
}

/// The file on the thread that decodes it.
struct Film {
    file: PathBuf,
    work: Arc<Work>,
    asset: Retained<AVURLAsset>,
    track: Retained<AVAssetTrack>,
    size: PixelSize,
    seconds: f64,
    rate: f64,
    reading: Option<Reading>,
}

/// The file as it is decoded for one place.
struct Reading {
    work: Arc<Work>,
    reader: Retained<AVAssetReader>,
    output: Retained<AVAssetReaderTrackOutput>,
    /// Every frame has this size.
    whole: PixelSize,
    /// The frame that is up, and the one after it.
    up: Option<Shot>,
    after: Option<Shot>,
    /// Where in the loop it was asked for last.
    at: f64,
    /// Whether the frame that is up was given out for this part of it.
    given: Option<(PixelSize, Rect)>,
}

struct Shot {
    seconds: f64,
    buffer: CFRetained<CVPixelBuffer>,
}

impl Reel {
    pub fn open(file: &Path) -> Result<Self, FilmError> {
        Self::open_until(file, &Cancel::new())
    }

    /// `cancel` ends the waiting, here and for every frame. Whatever macOS was busy with is let go together with the reel.
    pub fn open_until(file: &Path, cancel: &Cancel) -> Result<Self, FilmError> {
        let work = Arc::new(Work::default());
        let (asks, asked) = channel::<Ask>();
        let (tell, opened) = sync_channel(1);
        let (own, file) = (work.clone(), file.to_owned());
        let decode = move || {
            let mut film = match Film::open(file, own) {
                Ok(film) => film,
                Err(problem) => return drop(tell.send(Err(problem))),
            };
            if tell.send(Ok((film.size, film.seconds, film.rate))).is_err() {
                return;
            }
            while let Ok(Ask { at, size, part, answer }) = asked.recv() {
                if answer.send(film.frame(at, size, part)).is_err() {
                    return;
                }
            }
        };
        std::thread::Builder::new().name("reel".into()).spawn(decode).map_err(|error| FilmError::Failed(error.to_string()))?;
        let (size, seconds, rate) = patient(&opened, cancel).inspect_err(|_| work.end())?;
        Ok(Self { size, seconds, rate, asks, work, cancel: cancel.clone() })
    }

    /// How many pixels the loop has.
    pub fn size(&self) -> PixelSize {
        self.size
    }

    /// How long one round takes.
    pub fn seconds(&self) -> f64 {
        self.seconds
    }

    /// Frames a second.
    pub fn rate(&self) -> f64 {
        self.rate
    }

    /// The frame that is up so many seconds after the loop began, over any number of rounds. `part` of it, in shares, fills
    /// `size` pixels. Nothing when it is the one that was given last.
    ///
    /// Made for going forward: whatever lies between two times is decoded and left out.
    pub fn frame(&mut self, at: f64, size: PixelSize, part: Rect) -> Result<Option<Drawn>, FilmError> {
        let (answer, wait) = sync_channel(1);
        self.asks.send(Ask { at, size, part, answer }).map_err(|_| FilmError::Unreadable)?;
        patient(&wait, &self.cancel)
    }
}

impl Drop for Reel {
    fn drop(&mut self) {
        self.work.end();
    }
}

/// Waits for the thread that decodes: until it answers, somebody stops this, or it takes too long.
fn patient<T>(wait: &Receiver<Result<T, FilmError>>, cancel: &Cancel) -> Result<T, FilmError> {
    let began = Instant::now();
    loop {
        if cancel.is_cancelled() {
            return Err(FilmError::Cancelled);
        }
        match wait.recv_timeout(Duration::from_millis(50)) {
            Ok(answer) => return answer,
            Err(RecvTimeoutError::Disconnected) => return Err(FilmError::Unreadable),
            Err(RecvTimeoutError::Timeout) if began.elapsed() > PATIENCE => {
                return Err(FilmError::Failed("macOS got stuck on this loop. It may be damaged.".into()));
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

impl Film {
    fn open(file: PathBuf, work: Arc<Work>) -> Result<Self, FilmError> {
        if !file.is_file() {
            return Err(FilmError::Unreadable);
        }
        // SAFETY: documented calls on a file of our own; what isn't loaded yet is loaded while they wait.
        let (asset, track, natural, seconds, rate) = guarded(|| unsafe {
            let url = NSURL::from_file_path(&file).ok_or(FilmError::Unreadable)?;
            let precise = dictionary(&[(AVURLAssetPreferPreciseDurationAndTimingKey, &NSNumber::new_bool(true))]);
            let asset = AVURLAsset::URLAssetWithURL_options(&url, Some(&precise));
            #[allow(deprecated)]
            let track = asset.tracksWithMediaType(AVMediaTypeVideo.ok_or(FilmError::Unreadable)?).firstObject();
            let track = track.ok_or(FilmError::Unreadable)?;
            let (size, range, rate) = (track.naturalSize(), track.timeRange(), track.nominalFrameRate());
            Ok((asset, track, size, range.duration.seconds(), f64::from(rate)))
        })?;
        let size = PixelSize::new(natural.width.round() as u32, natural.height.round() as u32);
        if size.width == 0 || size.height == 0 || !seconds.is_finite() || seconds <= 0.0 {
            return Err(FilmError::Unreadable);
        }
        let rate = if rate.is_finite() && rate > 0.0 { rate.clamp(1.0, 120.0) } else { 30.0 };
        Ok(Self { file, work, asset, track, size, seconds, rate, reading: None })
    }

    fn frame(&mut self, at: f64, size: PixelSize, part: Rect) -> Result<Option<Drawn>, FilmError> {
        // Once more from anew: macOS ends a decoding when it needs the hardware, when the Mac has slept, or when there is
        // another file by now.
        self.try_frame(at, size, part).or_else(|problem| {
            if self.work.is_over() {
                return Err(problem);
            }
            self.reading = None;
            *self = Self::open(self.file.clone(), self.work.clone())?;
            self.try_frame(at, size, part)
        })
    }

    fn try_frame(&mut self, at: f64, size: PixelSize, part: Rect) -> Result<Option<Drawn>, FilmError> {
        // So close to the end that there is nothing left to open: the first frame comes next.
        let at = Some(at.rem_euclid(self.seconds)).filter(|at| self.seconds - at > 1.0 / f64::from(CLOCK)).unwrap_or(0.0);
        let whole = whole(size, part, self.size);
        // Times are rounded to the file's own clock.
        let now = at + 0.25 / self.rate;
        let goes_on = |reading: &Reading| {
            let ahead = (now - reading.at).rem_euclid(self.seconds);
            reading.whole == whole && ahead < FAR.min(self.seconds)
        };
        if !self.reading.as_ref().is_some_and(goes_on) {
            self.reading = None;
        }
        let reading = match &mut self.reading {
            Some(reading) => reading,
            None => self.reading.insert(Reading::open(&self.asset, &self.track, &self.work, whole, at..self.seconds)?),
        };
        if now < reading.at {
            reading.start_over(self.seconds)?;
        }
        reading.at = now;
        reading.go_to(now)?;
        let asked = Some((size, part));
        if reading.given == asked {
            return Ok(None);
        }
        let up = reading.up.as_ref().ok_or(FilmError::Unreadable)?;
        let drawn = cut(&up.buffer, size, part)?;
        reading.given = asked;
        Ok(Some(drawn))
    }
}

impl Reading {
    fn open(asset: &AVURLAsset, track: &AVAssetTrack, work: &Arc<Work>, whole: PixelSize, span: Range<f64>) -> Result<Self, FilmError> {
        if work.is_over() {
            return Err(FilmError::Cancelled);
        }
        // SAFETY: documented settings, and only this thread uses the reader.
        let (reader, output) = guarded(|| unsafe {
            let number = |value: u32| NSNumber::new_u32(value);
            let wants = dictionary(&[
                (ns(kCVPixelBufferPixelFormatTypeKey), &number(u32::from_be_bytes(*b"BGRA"))),
                (ns(kCVPixelBufferWidthKey), &number(whole.width)),
                (ns(kCVPixelBufferHeightKey), &number(whole.height)),
            ]);
            let output = AVAssetReaderTrackOutput::assetReaderTrackOutputWithTrack_outputSettings(track, Some(&wants));
            output.setAlwaysCopiesSampleData(false);
            // Lets the same decoder begin again, so the end meets the beginning without a gap.
            output.setSupportsRandomAccess(true);
            let reader = AVAssetReader::assetReaderWithAsset_error(asset).map_err(|error| failed(Some(&error)))?;
            if !reader.canAddOutput(&output) {
                return Err(FilmError::Unreadable);
            }
            reader.addOutput(&output);
            // Not further than the loop goes: behind its last frame macOS hands out a black one.
            reader.setTimeRange(CMTimeRange { start: time(span.start), duration: time(span.end - span.start) });
            if !reader.startReading() {
                return Err(failed(reader.error().as_deref()));
            }
            Ok((reader, output))
        })?;
        Ok(Self { work: work.clone(), reader, output, whole, up: None, after: None, at: span.start, given: None })
    }

    /// Decodes until the next frame comes after `now`.
    fn go_to(&mut self, now: f64) -> Result<(), FilmError> {
        loop {
            if self.after.is_none() {
                self.after = self.next()?;
            }
            // The first one counts from wherever the reading began.
            match self.after.take_if(|after| after.seconds <= now || self.up.is_none()) {
                Some(next) => (self.up, self.given) = (Some(next), None),
                None => return Ok(()),
            }
        }
    }

    /// From the loop's beginning. What is up stays up until its first frame is there.
    fn start_over(&mut self, seconds: f64) -> Result<(), FilmError> {
        // A reader only takes a new range once it has given everything of the one before.
        while self.next()?.is_some() {}
        // SAFETY: as documented, after the last frame.
        guarded(|| unsafe {
            let all = CMTimeRange { start: time(0.0), duration: time(seconds) };
            self.output.resetForReadingTimeRanges(&NSArray::from_retained_slice(&[NSValue::valueWithCMTimeRange(all)]));
            Ok(())
        })?;
        self.after = None;
        Ok(())
    }

    /// Nothing at the end of the file.
    fn next(&self) -> Result<Option<Shot>, FilmError> {
        // SAFETY: only this thread reads.
        guarded(|| unsafe {
            loop {
                if self.work.is_over() {
                    return Err(FilmError::Cancelled);
                }
                let Some(sample) = self.output.copyNextSampleBuffer() else {
                    return match self.reader.status() {
                        AVAssetReaderStatus::Failed | AVAssetReaderStatus::Cancelled => Err(failed(self.reader.error().as_deref())),
                        _ => Ok(None),
                    };
                };
                if let Some(buffer) = sample.image_buffer() {
                    return Ok(Some(Shot { seconds: sample.presentation_time_stamp().seconds(), buffer }));
                }
            }
        })
    }
}

impl Drop for Reading {
    fn drop(&mut self) {
        // SAFETY: on the thread that reads, as documented.
        let _ = guarded(|| {
            unsafe { self.reader.cancelReading() };
            Ok(())
        });
    }
}

/// How large the whole frame is decoded so that `part` of it has `size` pixels. Never larger than the film: beyond that there is
/// nothing more to see.
fn whole(size: PixelSize, part: Rect, film: PixelSize) -> PixelSize {
    let (across, down) = (f64::from(size.width) / part.width.max(0.01), f64::from(size.height) / part.height.max(0.01));
    let share = (across / f64::from(film.width)).max(down / f64::from(film.height)).min(1.0);
    let side = |film: u32| ((f64::from(film) * share).round() as u32).max(1);
    PixelSize::new(side(film.width), side(film.height))
}

/// Copies the part out. When the film has fewer pixels than were asked for, so does the picture: the screen enlarges it.
fn cut(buffer: &CVPixelBuffer, size: PixelSize, part: Rect) -> Result<Drawn, FilmError> {
    struct Locked<'a>(&'a CVPixelBuffer);
    impl Drop for Locked<'_> {
        fn drop(&mut self) {
            // SAFETY: locked the same way below.
            unsafe { CVPixelBufferUnlockBaseAddress(self.0, CVPixelBufferLockFlags::ReadOnly) };
        }
    }
    let (across, down) = (CVPixelBufferGetWidth(buffer), CVPixelBufferGetHeight(buffer));
    let side = |all: usize, share: f64, most: u32| ((all as f64 * share).round() as usize).clamp(1, all).min((most as usize).max(1));
    let (width, height) = (side(across, part.width, size.width), side(down, part.height, size.height));
    let start =
        |all: usize, middle: f64, side: usize| ((all as f64 * middle - side as f64 / 2.0).round().max(0.0) as usize).min(all - side);
    let (left, top) = (start(across, part.mid_x(), width), start(down, part.mid_y(), height));
    // SAFETY: unlocked when `_locked` goes, after the last use of the pixels.
    let status = unsafe { CVPixelBufferLockBaseAddress(buffer, CVPixelBufferLockFlags::ReadOnly) };
    if status != 0 {
        return Err(FilmError::Failed(format!("A frame couldn't be opened (CoreVideo {status}).")));
    }
    let _locked = Locked(buffer);
    let (base, stride) = (CVPixelBufferGetBaseAddress(buffer).cast::<u8>(), CVPixelBufferGetBytesPerRow(buffer));
    if base.is_null() || stride < across * 4 {
        return Err(FilmError::Failed("A frame has no pixels.".into()));
    }
    // SAFETY: CoreVideo's own numbers, and nobody writes to a decoded frame.
    let from = unsafe { std::slice::from_raw_parts(base, stride * (down - 1) + across * 4) };
    // SAFETY: zeroes are bytes like any other.
    let mut bgra = unsafe { Arc::<[u8]>::new_zeroed_slice(width * height * 4).assume_init() };
    if let Some(to) = Arc::get_mut(&mut bgra) {
        for (to, from) in to.chunks_exact_mut(width * 4).zip(from.chunks(stride).skip(top)) {
            to.copy_from_slice(&from[left * 4..(left + width) * 4]);
        }
    }
    Ok(Drawn::new(width, height, bgra))
}

/// An Objective-C exception comes back as an error, and what the calls leave to be released later goes at the end.
fn guarded<T>(work: impl FnOnce() -> Result<T, FilmError>) -> Result<T, FilmError> {
    exception::catch(AssertUnwindSafe(|| autoreleasepool(|_| work()))).unwrap_or_else(|thrown| {
        Err(FilmError::Failed(thrown.map_or_else(|| "macOS threw nothing.".into(), |thrown| format!("macOS threw {thrown:?}"))))
    })
}

fn failed(error: Option<&NSError>) -> FilmError {
    error.map_or(FilmError::Unreadable, |error| FilmError::Failed(format!("{} ({})", error.localizedDescription(), error.code())))
}

fn time(seconds: f64) -> CMTime {
    // SAFETY: only fills in a struct.
    unsafe { CMTime::new((seconds * f64::from(CLOCK)).round() as i64, CLOCK) }
}

fn ns(text: &CFString) -> &NSString {
    // SAFETY: CFString and NSString are the same object.
    unsafe { &*(&raw const *text).cast() }
}

fn dictionary(entries: &[(&NSString, &AnyObject)]) -> Retained<NSDictionary<NSString, AnyObject>> {
    let (keys, values): (Vec<&NSString>, Vec<&AnyObject>) = entries.iter().copied().unzip();
    NSDictionary::from_slices(&keys, &values)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoded_as_large_as_needed_and_never_larger_than_the_film() {
        let film = PixelSize::new(3840, 2160);
        let all = Rect::new(0.0, 0.0, 1.0, 1.0);
        assert_eq!(whole(PixelSize::new(960, 540), all, film), PixelSize::new(960, 540));
        assert_eq!(whole(PixelSize::new(9000, 5000), all, film), film);
        // A narrower place cuts off the sides: the height decides.
        let middle = Rect::new(0.25, 0.0, 0.5, 1.0);
        assert_eq!(whole(PixelSize::new(960, 1080), middle, film), PixelSize::new(1920, 1080));
        // Three times closer.
        let close = Rect::new(0.3, 0.3, 1.0 / 3.0, 1.0 / 3.0);
        assert_eq!(whole(PixelSize::new(640, 360), close, film), PixelSize::new(1920, 1080));
    }

    #[test]
    fn a_decoder_that_hangs_is_left_behind() {
        let (asks, asked) = channel();
        let (work, cancel) = (Arc::new(Work::default()), Cancel::new());
        let size = PixelSize::new(8, 8);
        let mut reel = Reel { size, seconds: 1.0, rate: 30.0, asks, work: work.clone(), cancel: cancel.clone() };
        let stops = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            cancel.cancel();
        });
        let began = Instant::now();
        assert_eq!(reel.frame(0.0, size, Rect::new(0.0, 0.0, 1.0, 1.0)).err(), Some(FilmError::Cancelled));
        assert!(began.elapsed() < Duration::from_secs(5));
        stops.join().expect("no panic");
        drop((reel, asked));
        assert!(work.is_over());
    }

    #[test]
    fn what_is_over_is_ended_and_nothing_begins_again() {
        struct NoPhotos;
        impl freshcoat_render::PhotoSource for NoPhotos {
            fn file(&self, _: &freshcoat_kit::PhotoBaseSource) -> Option<PathBuf> {
                None
            }
        }
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/live");
        std::fs::create_dir_all(&folder).expect("a folder for the test");
        let file = folder.join(format!("reel-{}.mov", std::process::id()));
        let (size, all) = (PixelSize::new(320, 192), Rect::new(0.0, 0.0, 1.0, 1.0));
        let (renderer, recipe) = (freshcoat_render::WallpaperRenderer::shared(), freshcoat_kit::Samples::pictures()[0].recipe.clone());
        let frame = &mut |_| renderer.image(&recipe, size, freshcoat_render::Quality::Draft, &NoPhotos, &Cancel::new());
        crate::write(&file, size, 60, &Cancel::new(), &|_| {}, frame).expect("a film");

        let work = Arc::new(Work::default());
        let mut film = Film::open(file.clone(), work.clone()).expect("a film");
        assert!(film.frame(0.0, size, all).is_ok_and(|frame| frame.is_some()));
        work.end();
        // Nobody but the thread that reads stops the reader.
        let reader = film.reading.as_ref().expect("a reading").reader.clone();
        // SAFETY: only reads a number.
        let status = || unsafe { reader.status() };
        assert_eq!(status(), AVAssetReaderStatus::Reading);
        assert_eq!(film.frame(1.0, size, all).err(), Some(FilmError::Cancelled));
        film.reading = None;
        assert_eq!(status(), AVAssetReaderStatus::Cancelled);
        assert_eq!(film.frame(0.0, size, all).err(), Some(FilmError::Cancelled));
        std::fs::remove_file(&file).expect("the test's own");
    }
}

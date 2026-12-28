//! Writes HEVC files the lock screen plays: ten bits, the colours of the still, a key frame every second, no sound.

use std::cell::Cell;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::ptr::{NonNull, null_mut};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{RecvTimeoutError, sync_channel};
use std::time::{Duration, Instant};

use block2::RcBlock;
use freshcoat_kit::PixelSize;
use freshcoat_render::{Bitmap, Cancel, RenderError};
use objc2::rc::Retained;
use objc2_av_foundation::{
    AVAssetWriter, AVAssetWriterInput, AVAssetWriterInputPixelBufferAdaptor, AVAssetWriterStatus, AVFileTypeQuickTimeMovie,
    AVMediaTypeVideo, AVVideoCodecKey, AVVideoCodecTypeHEVC, AVVideoColorPrimaries_ITU_R_709_2, AVVideoColorPrimariesKey,
    AVVideoColorPropertiesKey, AVVideoCompressionPropertiesKey, AVVideoHeightKey, AVVideoTransferFunction_IEC_sRGB,
    AVVideoTransferFunctionKey, AVVideoWidthKey, AVVideoYCbCrMatrix_ITU_R_709_2, AVVideoYCbCrMatrixKey,
};
use objc2_core_media::CMTime;
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferPool, kCVPixelBufferPoolAllocationThresholdKey, kCVReturnWouldExceedAllocationThreshold,
};
use objc2_foundation::NSNumber;
use objc2_video_toolbox::{
    kVTCompressionPropertyKey_AllowFrameReordering, kVTCompressionPropertyKey_ExpectedFrameRate,
    kVTCompressionPropertyKey_MaxKeyFrameInterval, kVTCompressionPropertyKey_ProfileLevel, kVTCompressionPropertyKey_Quality,
    kVTProfileLevel_HEVC_Main10_AutoLevel,
};

use crate::av::{self, BGRA, Buffer, Passed, Quiet, Room, Turn, check, guarded, named, ns, settings};

pub const SECONDS: f64 = 16.0;
pub const FRAMES_PER_SECOND: u32 = 30;

/// No side is longer: beyond this decoding costs more than anybody sees.
pub(crate) const LONGEST: u32 = 3840;
/// With less free space, as Finder counts it, nothing is started.
const ROOM: u64 = 3_000_000_000;
/// With less that is really empty, nothing is started either, and what is running stops: macOS clears its caches in its own time.
const LAST_ROOM: u64 = 500_000_000;
/// The encoder never takes this long for a frame. Counted while the Mac is awake.
const PATIENCE: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilmError {
    Cancelled,
    /// Less than 3 GB are free, caches macOS can clear away counted as free.
    DiskFull,
    /// Not a video macOS can play, or a damaged one.
    Unreadable,
    /// Under half a second: nothing to loop.
    TooShort,
    Failed(String),
}

impl std::fmt::Display for FilmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Cancelled => "The film was stopped.",
            Self::DiskFull => "There is less than 3 GB of free space on this Mac.",
            Self::Unreadable => "This isn't a video macOS can play, or it is damaged.",
            Self::TooShort => "This video is too short to loop.",
            Self::Failed(reason) => reason,
        })
    }
}

impl std::error::Error for FilmError {}

impl From<RenderError> for FilmError {
    fn from(error: RenderError) -> Self {
        match error {
            RenderError::Cancelled => Self::Cancelled,
            other => Self::Failed(other.to_string()),
        }
    }
}

/// The size a film for something of this size has: at most `LONGEST`, and even, because its colours have half the pixels.
pub(crate) fn film_size(size: PixelSize) -> PixelSize {
    let scale = (f64::from(LONGEST) / f64::from(size.width.max(size.height))).min(1.0);
    let even = |side: u32| (((f64::from(side) * scale / 2.0).round() as u32) * 2).max(2);
    PixelSize::new(even(size.width), even(size.height))
}

/// Writes frames 0..count to a HEVC file. Asks for the first few of them twice.
///
/// The file is at `to` when it is finished and not before. Waits for its turn when another film is being made.
pub fn write(
    to: &Path,
    size: PixelSize,
    count: u32,
    cancel: &Cancel,
    progress: &dyn Fn(f32),
    frame: &mut dyn FnMut(u32) -> Result<Bitmap, RenderError>,
) -> Result<(), FilmError> {
    let turn = Turn::wait(cancel)?;
    let _quiet = Quiet::new();
    write_now(&turn, to, size, count, cancel, progress, frame)
}

/// The same for whoever has the turn already.
pub(crate) fn write_now(
    _: &Turn,
    to: &Path,
    size: PixelSize,
    count: u32,
    cancel: &Cancel,
    progress: &dyn Fn(f32),
    frame: &mut dyn FnMut(u32) -> Result<Bitmap, RenderError>,
) -> Result<(), FilmError> {
    if count == 0 {
        return Err(FilmError::Failed("A film needs a frame.".into()));
    }
    let step = Step { value: 1, scale: FRAMES_PER_SECOND as i32 };
    let mut drawn = |index: u32, film: &Film| {
        check(cancel)?;
        let picture = frame(index)?;
        if picture.size() != size {
            return Err(FilmError::Failed(format!("Frame {index} is {} instead of {}.", picture.size().text(), size.text())));
        }
        let buffer = film.buffer(cancel)?;
        av::fill(&buffer, &picture)?;
        Ok(buffer)
    };
    let quality = if count > FRAMES_PER_SECOND { fitting(to, size, step, BGRA, None, cancel, &mut drawn)? } else { BEST };
    let mut film = Film::begin(to, size, step, BGRA, quality)?;
    for index in 0..count {
        let buffer = drawn(index, &film)?;
        film.append(&buffer, cancel)?;
        progress((index + 1) as f32 / (count + 1) as f32);
    }
    film.finish(cancel)?;
    progress(1.0);
    Ok(())
}

/// Makes the folder and looks whether a film may be started there.
pub(crate) fn has_room(folder: &Path) -> Result<(), FilmError> {
    fs::create_dir_all(folder).map_err(unsaved)?;
    let is_full = Room::at(folder).is_some_and(|room| room.available < ROOM || room.empty < LAST_ROOM);
    if is_full { Err(FilmError::DiskFull) } else { Ok(()) }
}

/// How long a frame stays: `value / scale` seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Step {
    pub value: i32,
    pub scale: i32,
}

impl Step {
    pub fn at(self, index: i64) -> CMTime {
        av::time(index * i64::from(self.value), self.scale)
    }

    pub fn rate(self) -> f64 {
        f64::from(self.scale) / f64::from(self.value)
    }
}

/// A film being written. Dropped before it is finished, it leaves nothing behind.
pub(crate) struct Film {
    writer: Retained<AVAssetWriter>,
    input: Retained<AVAssetWriterInput>,
    adaptor: Retained<AVAssetWriterInputPixelBufferAdaptor>,
    /// A folder of its own beside `to`.
    draft: PathBuf,
    to: PathBuf,
    step: Step,
    written: i64,
    is_closed: bool,
    /// How long the encoder may take for anything. Nothing any more once it took too long.
    patience: Cell<Duration>,
}

impl Film {
    /// `quality`: how much of the picture the encoder keeps, 0 to 1. The size follows from what moves, see `fitting`.
    pub fn begin(to: &Path, size: PixelSize, step: Step, format: u32, quality: f64) -> Result<Self, FilmError> {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        if size != film_size(size) {
            return Err(FilmError::Failed(format!("A film can't be {}.", size.text())));
        }
        let folder = to.parent().ok_or_else(|| FilmError::Failed("A film needs a folder.".into()))?;
        has_room(folder)?;
        let name = to.file_name().unwrap_or_default().to_string_lossy();
        // A folder, because AVFoundation puts files of its own beside the one it writes and doesn't always remove them.
        let draft = folder.join(format!(".{name}.{}-{}.tmp", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&draft).map_err(unsaved)?;
        let (writer, input, adaptor) = guarded(|| open(&draft, size, step, format, quality)).flatten().inspect_err(|_| {
            let _ = fs::remove_dir_all(&draft);
        })?;
        let patience = Cell::new(PATIENCE);
        Ok(Self { writer, input, adaptor, draft, to: to.into(), step, written: 0, is_closed: false, patience })
    }

    /// An empty frame of the encoder's own, as soon as one is free: a few of them are enough, and each takes 30 MB.
    pub fn buffer(&self, cancel: &Cancel) -> Result<Buffer, FilmError> {
        const MOST: i32 = 3;
        let began = Instant::now();
        loop {
            check(cancel)?;
            let (status, buffer) = guarded(|| {
                // SAFETY: the pool lives as long as the writer writes, and `buffer` takes the frame.
                unsafe {
                    let pool = self.adaptor.pixelBufferPool().ok_or_else(|| self.error())?;
                    let limit = settings(&[(ns(kCVPixelBufferPoolAllocationThresholdKey), &NSNumber::new_i32(MOST))]);
                    let mut buffer = null_mut();
                    let to = NonNull::from(&mut buffer);
                    let status = CVPixelBufferPool::create_pixel_buffer_with_aux_attributes(None, &pool, Some(av::cf(&limit)), to);
                    Ok::<_, FilmError>((status, buffer))
                }
            })??;
            // Besides having none left, CoreVideo says no on a very busy Mac now and then, and yes a moment later.
            let is_out = status == kCVReturnWouldExceedAllocationThreshold;
            let waits = if is_out { self.patience.get() } else { Duration::from_secs(5) };
            if status == 0 || began.elapsed() > waits {
                if is_out {
                    self.patience.set(Duration::ZERO);
                }
                return av::made(status, buffer);
            }
            std::thread::sleep(Duration::from_millis(3));
        }
    }

    /// Adds the next frame, as soon as the encoder takes one.
    pub fn append(&mut self, buffer: &CVPixelBuffer, cancel: &Cancel) -> Result<(), FilmError> {
        if self.written % 30 == 29 && Room::at(&self.draft).is_some_and(|room| room.empty < LAST_ROOM) {
            return Err(FilmError::DiskFull);
        }
        av::tag(buffer);
        let began = Instant::now();
        loop {
            check(cancel)?;
            let is_taken = guarded(|| {
                // SAFETY: the frame lives, and the writer keeps it as long as it needs it.
                unsafe {
                    if self.writer.status() != AVAssetWriterStatus::Writing {
                        return Err(self.error());
                    }
                    if !self.input.isReadyForMoreMediaData() {
                        return Ok(false);
                    }
                    let at = self.step.at(self.written);
                    if self.adaptor.appendPixelBuffer_withPresentationTime(buffer, at) { Ok(true) } else { Err(self.error()) }
                }
            })??;
            if is_taken {
                self.written += 1;
                return Ok(());
            }
            if began.elapsed() > self.patience.get() {
                self.patience.set(Duration::ZERO);
                return Err(FilmError::Failed("The encoder stopped taking frames.".into()));
            }
            std::thread::sleep(Duration::from_millis(3));
        }
    }

    /// Closes the file and puts it in its place.
    pub fn finish(mut self, cancel: &Cancel) -> Result<(), FilmError> {
        self.close(cancel)?;
        // Without this a power cut can leave a finished name on an empty file.
        let film = self.draft.join(FILM);
        File::open(&film).and_then(|file| file.sync_all()).map_err(unsaved)?;
        fs::rename(&film, &self.to).map_err(unsaved)
    }

    /// Closes the file only to see how many bytes it has.
    fn weigh(mut self, cancel: &Cancel) -> Result<u64, FilmError> {
        self.close(cancel)?;
        fs::metadata(self.draft.join(FILM)).map(|about| about.len()).map_err(unsaved)
    }

    fn close(&mut self, cancel: &Cancel) -> Result<(), FilmError> {
        let (done, wait) = sync_channel::<()>(1);
        guarded(|| {
            let done = RcBlock::new(move || {
                let _ = done.try_send(());
            });
            // SAFETY: every frame is in, and the block only sends.
            unsafe {
                self.input.markAsFinished();
                self.writer.endSessionAtSourceTime(self.step.at(self.written));
                self.writer.finishWritingWithCompletionHandler(&done);
            }
        })?;
        let began = Instant::now();
        loop {
            match wait.recv_timeout(Duration::from_millis(50)) {
                Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) if began.elapsed() > self.patience.get() => {
                    self.patience.set(Duration::ZERO);
                    return Err(FilmError::Failed("The film couldn't be closed.".into()));
                }
                Err(RecvTimeoutError::Timeout) => check(cancel)?,
            }
        }
        // SAFETY: only asks.
        if guarded(|| unsafe { self.writer.status() })? != AVAssetWriterStatus::Completed {
            return Err(self.error());
        }
        self.is_closed = true;
        Ok(())
    }

    fn error(&self) -> FilmError {
        // SAFETY: only asks.
        guarded(|| av::write_error(unsafe { self.writer.error() }.as_deref())).unwrap_or_else(|thrown| thrown)
    }
}

impl Drop for Film {
    fn drop(&mut self) {
        let draft = std::mem::take(&mut self.draft);
        if self.is_closed {
            let _ = fs::remove_dir_all(&draft);
            return;
        }
        let work = Passed::new((self.writer.clone(), self.input.clone(), self.adaptor.clone()));
        aside(self.patience.get(), move || {
            let (writer, ..) = &work.get();
            // SAFETY: stops what runs, and nobody writes any more; an exception because nothing ran is caught.
            let _ = guarded(|| unsafe { writer.cancelWriting() });
            let _ = fs::remove_dir_all(&draft);
        });
    }
}

/// Does this on a thread of its own and waits for it no longer than that: an encoder that hangs doesn't let itself be stopped either,
/// and whoever waits for it holds up every other film.
fn aside(patience: Duration, work: impl FnOnce() + Send + 'static) {
    let (done, wait) = sync_channel::<()>(0);
    let work = move || {
        let _quiet = Quiet::new();
        work();
        drop(done);
    };
    if std::thread::Builder::new().name("end of a film".into()).spawn(work).is_ok() {
        let _ = wait.recv_timeout(patience);
    }
}

/// Whether the process that began this draft is still there: this one, or another Freshcoat.
pub(crate) fn is_being_written(draft: &Path) -> bool {
    unsafe extern "C" {
        fn kill(pid: i32, signal: i32) -> i32;
    }
    // `.<name>.<process>-<number>.tmp`
    let stem = draft.file_stem().unwrap_or_default().to_string_lossy();
    let process = stem.rsplit('.').next().and_then(|last| last.split('-').next()?.parse::<i32>().ok());
    // SAFETY: signal 0 only asks. Somebody else's process says no, and isn't a Freshcoat that writes here.
    process.is_some_and(|process| process > 0 && unsafe { kill(process, 0) } == 0)
}

/// The film's name in its draft folder.
const FILM: &str = "film.mov";

type Opened = (Retained<AVAssetWriter>, Retained<AVAssetWriterInput>, Retained<AVAssetWriterInputPixelBufferAdaptor>);

fn open(draft: &Path, size: PixelSize, step: Step, format: u32, quality: f64) -> Result<Opened, FilmError> {
    let number = |value: u32| NSNumber::new_u32(value);
    // SAFETY: constants and the settings AVFoundation documents for them.
    unsafe {
        let compression = settings(&[
            (ns(kVTCompressionPropertyKey_ProfileLevel), ns(kVTProfileLevel_HEVC_Main10_AutoLevel)),
            (ns(kVTCompressionPropertyKey_Quality), &NSNumber::new_f64(quality)),
            (ns(kVTCompressionPropertyKey_MaxKeyFrameInterval), &number(step.rate().round() as u32)),
            (ns(kVTCompressionPropertyKey_ExpectedFrameRate), &NSNumber::new_f64(step.rate())),
            (ns(kVTCompressionPropertyKey_AllowFrameReordering), &NSNumber::new_bool(false)),
        ]);
        let colors = settings(&[
            (named(AVVideoColorPrimariesKey)?, named(AVVideoColorPrimaries_ITU_R_709_2)?),
            (named(AVVideoTransferFunctionKey)?, named(AVVideoTransferFunction_IEC_sRGB)?),
            (named(AVVideoYCbCrMatrixKey)?, named(AVVideoYCbCrMatrix_ITU_R_709_2)?),
        ]);
        let output = settings(&[
            (named(AVVideoCodecKey)?, named(AVVideoCodecTypeHEVC)?),
            (named(AVVideoWidthKey)?, &number(size.width)),
            (named(AVVideoHeightKey)?, &number(size.height)),
            (named(AVVideoColorPropertiesKey)?, &colors),
            (named(AVVideoCompressionPropertiesKey)?, &compression),
        ]);
        let writer = AVAssetWriter::assetWriterWithURL_fileType_error(&*av::url(&draft.join(FILM))?, named(AVFileTypeQuickTimeMovie)?)
            .map_err(|error| av::write_error(Some(&error)))?;
        writer.setShouldOptimizeForNetworkUse(true);
        writer.setDirectoryForTemporaryFiles(Some(&*av::url(draft)?));
        let video = named(AVMediaTypeVideo)?;
        if !writer.canApplyOutputSettings_forMediaType(Some(&output), video) {
            return Err(FilmError::Failed("This Mac can't write HEVC with ten bits.".into()));
        }
        let input = AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(video, Some(&output));
        input.setExpectsMediaDataInRealTime(false);
        input.setMediaTimeScale(step.scale);
        let adaptor =
            AVAssetWriterInputPixelBufferAdaptor::assetWriterInputPixelBufferAdaptorWithAssetWriterInput_sourcePixelBufferAttributes(
                &input,
                Some(&av::sized_settings(format, size)),
            );
        if !writer.canAddInput(&input) {
            return Err(FilmError::Failed("This Mac can't write a video of that size.".into()));
        }
        writer.addInput(&input);
        if !writer.startWriting() {
            return Err(av::write_error(writer.error().as_deref()));
        }
        writer.startSessionAtSourceTime(step.at(0));
        Ok((writer, input, adaptor))
    }
}

/// What is as good as the picture itself on a display.
const BEST: f64 = 0.8;
/// Below this colours of small things turn grey, and the picture would change as it starts to move. The few with thousands of
/// moving dots or lines take twice the room instead.
const WORST: f64 = 0.6;

/// The quality at which a film stays as small as it should be.
///
/// Encoders can keep to a size by themselves, but then the first frame, which has to look like the still, gets the least. So the
/// first few frames are filmed on trial: once a second the film has one like the first, the others are like the rest of these.
/// `most`: bits a second that are enough, when the frames come from a file that had no more either.
pub(crate) fn fitting(
    to: &Path,
    size: PixelSize,
    step: Step,
    format: u32,
    most: Option<f64>,
    cancel: &Cancel,
    frame: &mut dyn FnMut(u32, &Film) -> Result<Buffer, FilmError>,
) -> Result<f64, FilmError> {
    let bits = |film: Film| film.weigh(cancel).map(|bytes| bytes as f64 * 8.0);
    let mut trial = |quality: f64| {
        let mut film = Film::begin(to, size, step, format, quality)?;
        let first = frame(0, &film)?;
        film.append(&first, cancel)?;
        let one = bits(film)?;
        let mut film = Film::begin(to, size, step, format, quality)?;
        film.append(&first, cancel)?;
        drop(first);
        for index in 1..=TRIED {
            let next = frame(index, &film)?;
            film.append(&next, cancel)?;
        }
        let other = (bits(film)? - one).max(0.0) / f64::from(TRIED);
        Ok::<_, FilmError>(one + other * (step.rate() - 1.0))
    };
    let enough = enough(size, step, most);
    let mut quality = BEST;
    // Mostly the second trial fits. Some pictures shrink less than others.
    for _ in 0..3 {
        let second = trial(quality)?;
        if second <= enough * 1.1 || quality <= WORST {
            break;
        }
        // A tenth less quality is about 2.4 times smaller.
        quality = (quality - (second / enough).ln() / 8.6).max(WORST);
    }
    Ok(quality)
}

/// So many frames after the first one are filmed on trial.
pub(crate) const TRIED: u32 = 6;

/// The bytes a loop with nothing of a file's may take.
pub(crate) fn plenty(size: PixelSize) -> u64 {
    (enough(size, Step { value: 1, scale: FRAMES_PER_SECOND as i32 }, None) * SECONDS / 8.0) as u64
}

/// The bits a second a film may take: 50 MB for sixteen seconds on a 14" MacBook. Smooth pictures need far less.
fn enough(size: PixelSize, step: Step, most: Option<f64>) -> f64 {
    let pixels = f64::from(size.width) * f64::from(size.height) * step.rate();
    let plenty = pixels * 0.11;
    // macOS says 0 when it doesn't know a file's.
    let most = most.filter(|most| most.is_finite() && *most > 0.0);
    most.map_or(plenty, |most| most.clamp(pixels * 0.03, plenty)).max(200_000.0)
}

fn unsaved(error: std::io::Error) -> FilmError {
    if error.kind() == std::io::ErrorKind::StorageFull {
        FilmError::DiskFull
    } else {
        FilmError::Failed(format!("The film couldn't be saved: {error}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: PixelSize = PixelSize { width: 320, height: 200 };
    const STEP: Step = Step { value: 1, scale: 30 };

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/live").join(format!("{name}-{}", std::process::id()));
            fs::create_dir_all(&folder).expect("a folder for the test");
            Self(folder)
        }

        fn names(&self) -> Vec<String> {
            let files = fs::read_dir(&self.0).expect("the folder").flatten();
            files.map(|entry| entry.file_name().to_string_lossy().into_owned()).collect()
        }

        fn film(&self) -> Film {
            Film::begin(&self.0.join("one.mov"), SIZE, STEP, BGRA, BEST).expect("a film")
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn nobody_waits_for_an_encoder_that_hangs() {
        let folder = Folder::new("hangs");
        let film = folder.film();
        film.patience.set(Duration::from_millis(50));
        // As if it never gave its frames back.
        let _held = [(); 3].map(|()| film.buffer(&Cancel::new()).expect("a frame"));
        assert!(film.buffer(&Cancel::new()).is_err());
        assert_eq!(film.patience.get(), Duration::ZERO);
        drop(film);
        let began = Instant::now();
        aside(Duration::ZERO, || std::thread::sleep(Duration::from_secs(5)));
        assert!(began.elapsed() < Duration::from_secs(2), "{:?}", began.elapsed());
        // This one does let go, and then the draft is gone, too.
        while !folder.names().is_empty() {
            assert!(began.elapsed() < Duration::from_secs(30));
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_writer_that_failed_says_why() {
        let folder = Folder::new("failed");
        let cancel = Cancel::new();
        let failed = || {
            let mut film = folder.film();
            for _ in 0..2 {
                let frame = film.buffer(&cancel).expect("a frame");
                film.written = 0;
                // The second one at the time of the first.
                let _ = film.append(&frame, &cancel);
            }
            let began = Instant::now();
            // SAFETY: only asks.
            while unsafe { film.writer.status() } != AVAssetWriterStatus::Failed {
                assert!(began.elapsed() < Duration::from_secs(30));
                std::thread::sleep(Duration::from_millis(5));
            }
            let why = film.error();
            (film, why)
        };
        let (film, why) = failed();
        assert_eq!(film.buffer(&cancel).map(|_| ()), Err(why));
        drop(film);
        let (film, why) = failed();
        assert_eq!(film.finish(&cancel), Err(why));
        assert!(folder.names().is_empty(), "{:?}", folder.names());
    }

    #[test]
    fn a_trial_leaves_nothing_another_freshcoat_could_take_for_its_own() {
        let folder = Folder::new("trial");
        let mut asked = 0;
        let quality = fitting(&folder.0.join("one.mov"), SIZE, STEP, BGRA, None, &Cancel::new(), &mut |_, film| {
            asked += 1;
            let own = film.draft.file_name().expect("a name").to_string_lossy().into_owned();
            assert_eq!(folder.names(), [own]);
            film.buffer(&Cancel::new())
        });
        assert!(quality.is_ok_and(|quality| (WORST..=BEST).contains(&quality)));
        assert!(asked > TRIED);
        assert!(folder.names().is_empty(), "{:?}", folder.names());
    }

    #[test]
    fn an_unknown_rate_of_bits_is_no_limit() {
        let plenty = enough(SIZE, STEP, None);
        assert!([0.0, -1.0, f64::NAN, f64::INFINITY].iter().all(|most| enough(SIZE, STEP, Some(*most)) == plenty));
        let large = PixelSize::new(3840, 2160);
        assert_eq!(enough(large, STEP, Some(20e6)), 20e6);
        assert_eq!(enough(large, STEP, Some(1.0)), enough(large, STEP, None) * 3.0 / 11.0);
    }
}

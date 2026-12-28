//! Own videos: any file macOS can play becomes a loop like the drawn ones.

use std::cell::Cell;
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::time::{Duration, Instant};

use block2::RcBlock;
use freshcoat_kit::PixelSize;
use freshcoat_render::{Bitmap, Cancel};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2::{ClassType, Message};
use objc2_av_foundation::{
    AVAssetReader, AVAssetReaderStatus, AVAssetReaderVideoCompositionOutput, AVAssetTrack, AVAsynchronousKeyValueLoading, AVMediaTypeVideo,
    AVMutableVideoComposition, AVMutableVideoCompositionInstruction, AVMutableVideoCompositionLayerInstruction, AVURLAsset,
    AVURLAssetPreferPreciseDurationAndTimingKey,
};
use objc2_core_foundation::{CGAffineTransform, CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSNumber, NSString};

use crate::av::{self, Buffer, Converter, Passed, Quiet, TEN_BIT, Turn, check, guarded, named, settings};
use crate::film::{Film, FilmError, Step, TRIED, film_size, fitting};

/// The longest loop of a video.
const LONGEST_LOOP: f64 = 60.0;
/// How long its end takes to become its beginning.
const FADE: f64 = 1.0;
/// Under this there is nothing to loop.
const SHORTEST: f64 = 0.5;
/// Shorter loops are written several times over: starting again every second costs the lock screen more than a longer file.
const SHORTEST_FILE: f64 = 8.0;
/// How long macOS may think about a file or a frame. Counted while the Mac is awake.
const PATIENCE: Duration = Duration::from_secs(20);
const STUCK: &str = "macOS got stuck on this video. It may be damaged.";

/// The frame a video's loop starts with, as a photo for the library.
///
/// That isn't the file's very first one: the loop's end fades into the first second, so the loop starts right after it. Videos
/// that begin with a fade from black get a real picture that way, too.
pub fn first_frame(video: &Path) -> Result<Bitmap, FilmError> {
    let cancel = Cancel::new();
    twice(|| {
        let source = Source::open(video, &cancel)?;
        let mut frames = Frames::read(&source, source.plan.fade, 1)?;
        Converter::new()?.picture(&*frames.next(&cancel)?)
    })
}

/// Now and then macOS never hands over a frame of a video that is fine, and reads all of it the next time (macOS 27).
fn twice<T>(work: impl Fn() -> Result<T, FilmError>) -> Result<T, FilmError> {
    match work() {
        Err(FilmError::Failed(why)) if why == STUCK => work(),
        done => done,
    }
}

/// Makes any video macOS can read into a loop: upright, without sound, SDR, at most 3840 wide or high, at most 30 frames a
/// second, at most 60 s. Its end fades into its first second, so it has no jump. Its first frame is what `first_frame` gives.
///
/// The file is at `to` when it is finished and not before. Waits for its turn when another film is being made.
pub fn loop_from(video: &Path, to: &Path, cancel: &Cancel, progress: &dyn Fn(f32)) -> Result<(), FilmError> {
    let _turn = Turn::wait(cancel)?;
    let _quiet = Quiet::new();
    let furthest = Cell::new(0.0_f32);
    let progress = |share: f32| {
        furthest.set(furthest.get().max(share));
        progress(furthest.get());
    };
    twice(|| make_loop(video, to, cancel, &progress))
}

fn make_loop(video: &Path, to: &Path, cancel: &Cancel, progress: &dyn Fn(f32)) -> Result<(), FilmError> {
    let source = Source::open(video, cancel)?;
    let Plan { step, frames, fade } = source.plan;
    let length = frames - fade;
    let rounds = (SHORTEST_FILE * step.rate() / length as f64).ceil().max(1.0) as i64;
    let converter = Converter::new()?;
    let mut trial = None;
    let quality = fitting(to, source.size, step, TEN_BIT, Some(source.bits * 1.5), cancel, &mut |index, film| {
        if index == 0 {
            trial = None;
        }
        let trial = match &mut trial {
            Some(trial) => trial,
            None => trial.insert(Frames::read(&source, fade, length.min(i64::from(TRIED) + 1))?),
        };
        let frame = film.buffer(cancel)?;
        converter.convert(&*trial.next(cancel)?, &frame)?;
        Ok(frame)
    })?;
    drop(trial);
    let mut film = Film::begin(to, source.size, step, TEN_BIT, quality)?;
    let all = (rounds * length + 1) as f32;
    for round in 0..rounds {
        let mut body = Frames::read(&source, fade, length)?;
        let mut start = None;
        for index in 0..length {
            check(cancel)?;
            let frame = film.buffer(cancel)?;
            converter.convert(&*body.next(cancel)?, &frame)?;
            if let Some(into) = index.checked_sub(length - fade).filter(|into| *into >= 0) {
                if start.is_none() {
                    start = Some(Frames::read(&source, 0, fade)?);
                }
                if let Some(start) = &mut start {
                    let other = film.buffer(cancel)?;
                    converter.convert(&*start.next(cancel)?, &other)?;
                    mix(&frame, &other, smooth((into + 1) as f32 / (fade + 1) as f32))?;
                }
            }
            film.append(&frame, cancel)?;
            progress((round * length + index + 1) as f32 / all);
        }
    }
    film.finish(cancel)?;
    progress(1.0);
    Ok(())
}

fn smooth(share: f32) -> f32 {
    share * share * (3.0 - 2.0 * share)
}

/// Goes `share` of the way from `frame` to the other one. Both are 4:2:0 with ten bits, in the upper bits of sixteen.
fn mix(frame: &Buffer, other: &Buffer, share: f32) -> Result<(), FilmError> {
    let share = (share * 65536.0) as u32;
    av::pixels(other, false, |other| {
        av::pixels(frame, true, |frame| {
            for (frame, other) in frame.iter_mut().zip(other.iter()) {
                for (row, other) in frame.bytes.chunks_mut(frame.stride).zip(other.bytes.chunks(other.stride)) {
                    for (value, other) in row.as_chunks_mut::<2>().0.iter_mut().zip(other.as_chunks::<2>().0) {
                        let (is, goal) = (u32::from(u16::from_le_bytes(*value) >> 6), u32::from(u16::from_le_bytes(*other) >> 6));
                        let mixed = (is * (65536 - share) + goal * share + 32768) >> 16;
                        *value = ((mixed as u16) << 6).to_le_bytes();
                    }
                }
            }
        })
    })?
}

/// Which frames of the video the loop is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Plan {
    step: Step,
    /// How many of them, counted in steps from the video's start.
    frames: i64,
    /// How many of these the end fades into. The loop starts after them.
    fade: i64,
}

impl Plan {
    /// `shortest`: the shortest time between two frames of the file, in seconds.
    fn new(duration: f64, rate: f64, shortest: f64) -> Result<Self, FilmError> {
        let step = step(rate, shortest);
        // Durations are rounded to the file's own clock.
        let frames = (duration.min(LONGEST_LOOP + FADE) * step.rate() + 0.02).floor() as i64;
        if !duration.is_finite() || duration < SHORTEST - 0.01 || frames < 6 {
            return Err(FilmError::TooShort);
        }
        Ok(Self { step, frames, fade: ((FADE * step.rate()).round() as i64).min(frames / 3) })
    }
}

/// The film's own pace: the video's, if that is at most 30 a second, else every second or third frame of it.
///
/// `rate` is only the average. Phones leave out frames in dim light, screen recorders whenever nothing moves: then the shortest time
/// between two frames says which pace the video really has, and the film takes the usual one at or below that.
fn step(rate: f64, shortest: f64) -> Step {
    const KNOWN: [Step; 5] = [
        Step { value: 1001, scale: 24000 },
        Step { value: 1, scale: 24 },
        Step { value: 1, scale: 25 },
        Step { value: 1001, scale: 30000 },
        Step { value: 1, scale: 30 },
    ];
    let any = KNOWN[4];
    if !rate.is_finite() || rate <= 0.0 {
        return any;
    }
    let near = |pace: f64, share: f64| {
        let off = |known: &Step| (known.rate() - pace).abs();
        KNOWN.into_iter().min_by(|a, b| off(a).total_cmp(&off(b))).filter(|known| off(known) < pace * share)
    };
    let peak = if shortest.is_finite() && shortest > 0.0 { 1.0 / shortest } else { rate };
    // Twice a slow average is nobody's pace when there are long gaps.
    let is_average_of_gaps = rate < 23.0 && rate < peak * 0.9;
    // Clocks that count in milliseconds make the shortest time up to a hundredth too short.
    // A single short gap says nothing about all the others: never slower than the average.
    let is_enough = |known: &Step| is_average_of_gaps || known.rate() >= watchable(rate) * 0.988;
    let known = near(watchable(rate), 0.004).filter(|_| !is_average_of_gaps);
    known.or_else(|| near(watchable(peak), 0.012).filter(is_enough)).unwrap_or_else(|| {
        if rate < peak * 0.985 {
            KNOWN.into_iter().rfind(|known| known.rate() <= peak).filter(is_enough).unwrap_or(any)
        } else {
            Step { value: 100, scale: (watchable(rate) * 100.0).round().max(100.0) as i32 }
        }
    })
}

/// A pace of at most 30 that keeps the rhythm: each second or third frame, or each frame two or three times.
fn watchable(rate: f64) -> f64 {
    const FASTEST: f64 = 30.5;
    let pace = if rate > FASTEST { rate / (rate / FASTEST).ceil() } else { rate };
    let times = (23.5 / pace).ceil();
    if pace < 23.0 && pace * times <= FASTEST { pace * times } else { pace }
}

/// A video file opened and measured.
struct Source {
    asset: Retained<AVURLAsset>,
    track: Retained<AVAssetTrack>,
    /// How the film's pixels come from the file's: turned upright and made smaller.
    way: CGAffineTransform,
    size: PixelSize,
    plan: Plan,
    /// The first step that lies in the video. Its own first frame can come later than its sound.
    first: i64,
    /// Bits a second.
    bits: f64,
}

impl Source {
    fn open(video: &Path, cancel: &Cancel) -> Result<Self, FilmError> {
        if !video.is_file() {
            return Err(FilmError::Unreadable);
        }
        autoreleasepool(|_| {
            let asset = guarded(|| {
                let precise = settings(&[(unsafe { AVURLAssetPreferPreciseDurationAndTimingKey }, &NSNumber::new_bool(true))]);
                // SAFETY: the option is what AVFoundation documents.
                av::url(video).map(|url| unsafe { AVURLAsset::URLAssetWithURL_options(&url, Some(&precise)) })
            })??;
            load(&*asset, &["tracks", "duration", "hasProtectedContent"], cancel)?;
            // SAFETY: loaded, so this doesn't wait.
            let tracks = guarded(|| unsafe {
                if asset.hasProtectedContent() {
                    return Err(FilmError::Failed("This video is protected against copying.".into()));
                }
                #[allow(deprecated)]
                Ok(asset.tracksWithMediaType(named(AVMediaTypeVideo)?))
            })??;
            let mut found = None;
            for track in &tracks {
                let about = ["timeRange", "naturalSize", "preferredTransform", "nominalFrameRate", "minFrameDuration", "estimatedDataRate"];
                load(&*track, &[&about[..], &["enabled", "decodable"]].concat(), cancel)?;
                // SAFETY: loaded as above.
                let is_shown = guarded(|| unsafe { track.isEnabled() && track.isDecodable() && track.naturalSize().width >= 1.0 })?;
                if is_shown {
                    found = Some(track);
                    break;
                }
            }
            let track = found.ok_or(FilmError::Unreadable)?;
            // SAFETY: as above.
            let (time, natural, turn, rate, shortest, bits) = guarded(|| unsafe {
                let (time, size, turn) = (track.timeRange(), track.naturalSize(), track.preferredTransform());
                (time, size, turn, track.nominalFrameRate(), track.minFrameDuration(), track.estimatedDataRate())
            })?;
            let plan = Plan::new(av::seconds(time.duration), rate.into(), av::seconds(shortest))?;
            let (way, size) = upright(turn, natural)?;
            let first = (av::seconds(time.start).max(0.0) * plan.step.rate() - 0.001).ceil() as i64;
            Ok(Self { asset, track, way, size, plan, first, bits: bits.into() })
        })
    }

    /// What macOS does with the frames: turning, scaling, evening out their pace.
    ///
    /// They keep the colours of the file. The composition can be told others, but then it takes HDR for SDR and shows it washed
    /// out (macOS 27); `Converter` does it right.
    fn composition(&self) -> Retained<AVMutableVideoComposition> {
        // SAFETY: constants and values AVFoundation documents.
        unsafe {
            let layer = AVMutableVideoCompositionLayerInstruction::videoCompositionLayerInstructionWithAssetTrack(&self.track);
            layer.setTransform_atTime(self.way, av::time(0, 1));
            let instruction = AVMutableVideoCompositionInstruction::videoCompositionInstruction();
            instruction.setTimeRange(av::range(av::time(0, 1), self.plan.step.at(self.first + self.plan.frames + 2)));
            instruction.setLayerInstructions(&NSArray::from_slice(&[layer.as_super()]));
            #[allow(deprecated)]
            let composition = AVMutableVideoComposition::videoComposition();
            composition.setFrameDuration(self.plan.step.at(1));
            composition.setRenderSize(CGSize::new(self.size.width.into(), self.size.height.into()));
            composition.setInstructions(&NSArray::from_slice(&[ProtocolObject::from_ref(&**instruction)]));
            composition
        }
    }
}

/// Asks AVFoundation to look at the file, and waits for that no longer than `PATIENCE`.
fn load(what: &(impl AVAsynchronousKeyValueLoading + Message), keys: &[&str], cancel: &Cancel) -> Result<(), FilmError> {
    let (done, wait) = sync_channel::<()>(1);
    guarded(|| {
        let keys: Vec<Retained<NSString>> = keys.iter().map(|key| NSString::from_str(key)).collect();
        let done = RcBlock::new(move || {
            let _ = done.try_send(());
        });
        // SAFETY: the keys are the names of its properties, and the block only sends.
        unsafe { what.loadValuesAsynchronouslyForKeys_completionHandler(&NSArray::from_retained_slice(&keys), Some(&done)) };
    })?;
    patient(&wait, cancel).map(|_| ())
}

/// Waits for another thread: until it answers, somebody stops this, or it takes too long. Nothing when it is gone.
fn patient<T>(wait: &Receiver<T>, cancel: &Cancel) -> Result<Option<T>, FilmError> {
    let began = Instant::now();
    loop {
        check(cancel)?;
        match wait.recv_timeout(Duration::from_millis(50)) {
            Ok(answer) => return Ok(Some(answer)),
            Err(RecvTimeoutError::Disconnected) => return Ok(None),
            Err(RecvTimeoutError::Timeout) if began.elapsed() > PATIENCE => {
                return Err(FilmError::Failed(STUCK.into()));
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

/// iPhones write every video lying down and say how to turn it.
fn upright(turn: CGAffineTransform, natural: CGSize) -> Result<(CGAffineTransform, PixelSize), FilmError> {
    let CGAffineTransform { a, b, c, d, .. } = turn;
    let corners = [(0.0, 0.0), (natural.width, 0.0), (0.0, natural.height), (natural.width, natural.height)];
    let turned = corners.map(|(x, y)| CGPoint::new(a * x + c * y, b * x + d * y));
    let low = turned.iter().fold(CGPoint::new(f64::MAX, f64::MAX), |low, at| CGPoint::new(low.x.min(at.x), low.y.min(at.y)));
    let high = turned.iter().fold(CGPoint::new(f64::MIN, f64::MIN), |high, at| CGPoint::new(high.x.max(at.x), high.y.max(at.y)));
    let shown = CGRect::new(low, CGSize::new(high.x - low.x, high.y - low.y));
    let (width, height) = (shown.size.width, shown.size.height);
    if !(1.0..=65536.0).contains(&width) || !(1.0..=65536.0).contains(&height) {
        return Err(FilmError::Unreadable);
    }
    let size = film_size(PixelSize::new(width.round() as u32, height.round() as u32));
    let (across, down) = (f64::from(size.width) / width, f64::from(size.height) / height);
    let way = CGAffineTransform { a: a * across, b: b * down, c: c * across, d: d * down, tx: -low.x * across, ty: -low.y * down };
    Ok((way, size))
}

/// A frame and its place among those asked for.
type Placed = (i64, Buffer);

/// Frames of a video, decoded on a thread of their own: a file that makes macOS hang only costs that thread.
struct Frames {
    coming: Receiver<Result<Passed<Placed>, FilmError>>,
    /// The frame that is up, and the one after it. macOS only hands over frames that differ from the one before, so there can be
    /// a gap between them.
    up: Option<Buffer>,
    after: Option<Placed>,
    is_over: bool,
    /// Which one is asked for next.
    at: i64,
}

impl Frames {
    /// Frames `from..from + count` of the plan.
    fn read(source: &Source, from: i64, count: i64) -> Result<Self, FilmError> {
        let (step, start) = (source.plan.step, source.first + from);
        // SAFETY: a reader of a loaded file with the settings AVFoundation documents.
        let (reader, output) = guarded(|| unsafe {
            let tracks = NSArray::from_slice(&[&*source.track]);
            let wants = av::sized_settings(TEN_BIT, source.size);
            let output =
                AVAssetReaderVideoCompositionOutput::assetReaderVideoCompositionOutputWithVideoTracks_videoSettings(&tracks, Some(&wants));
            output.setVideoComposition(Some(&*source.composition()));
            output.setAlwaysCopiesSampleData(false);
            let reader = AVAssetReader::assetReaderWithAsset_error(&source.asset).map_err(|error| av::read_error(Some(&error)))?;
            if !reader.canAddOutput(&output) {
                return Err(FilmError::Unreadable);
            }
            reader.addOutput(&output);
            reader.setTimeRange(av::range(step.at(start), step.at(count)));
            if !reader.startReading() {
                return Err(av::read_error(reader.error().as_deref()));
            }
            Ok((reader, output))
        })??;
        let work = Passed::new(Reading { reader, output });
        Self::from_thread(move || {
            let reading = work.get();
            move || {
                let next = reading.next().transpose()?;
                Some(next.map(|(seconds, frame)| ((seconds * step.rate()).round() as i64 - start, frame)))
            }
        })
    }

    /// `open` and what it gives stay on the thread that decodes. It ends by itself once nobody wants its frames any more.
    fn from_thread<N: FnMut() -> Option<Result<Placed, FilmError>>>(open: impl FnOnce() -> N + Send + 'static) -> Result<Self, FilmError> {
        let (send, coming) = sync_channel(1);
        let decode = move || {
            let _quiet = Quiet::new();
            let mut next = open();
            while let Some(placed) = next() {
                let is_last = placed.is_err();
                if send.send(placed.map(Passed::new)).is_err() || is_last {
                    return;
                }
            }
        };
        std::thread::Builder::new().name("video".into()).spawn(decode).map_err(|error| FilmError::Failed(error.to_string()))?;
        Ok(Self { coming, up: None, after: None, is_over: false, at: 0 })
    }

    fn next(&mut self, cancel: &Cancel) -> Result<Buffer, FilmError> {
        loop {
            // The first one counts from the start: some videos begin with their sound.
            let is_time = |(place, _): &mut Placed| *place <= self.at || self.up.is_none();
            if let Some((_, frame)) = self.after.take_if(is_time) {
                self.up = Some(frame);
            }
            if self.is_over || self.after.is_some() {
                break;
            }
            match patient(&self.coming, cancel)? {
                Some(next) => self.after = Some(next?.get()),
                None => self.is_over = true,
            }
        }
        self.at += 1;
        self.up.clone().ok_or(FilmError::Unreadable)
    }
}

/// Belongs to the thread that decodes, because only that one may stop it: Apple forbids `cancelReading` while a frame is asked for.
struct Reading {
    reader: Retained<AVAssetReader>,
    output: Retained<AVAssetReaderVideoCompositionOutput>,
}

impl Reading {
    /// The next frame and when it comes, in seconds. Nothing at the end of the file.
    fn next(&self) -> Result<Option<(f64, Buffer)>, FilmError> {
        // SAFETY: only one thread reads.
        guarded(|| unsafe {
            loop {
                let Some(sample) = self.output.copyNextSampleBuffer() else {
                    return match self.reader.status() {
                        AVAssetReaderStatus::Completed => Ok(None),
                        AVAssetReaderStatus::Cancelled => Err(FilmError::Cancelled),
                        _ => Err(av::read_error(self.reader.error().as_deref())),
                    };
                };
                if let Some(image) = sample.image_buffer() {
                    return Ok(Some((av::seconds(sample.presentation_time_stamp()), image)));
                }
            }
        })
        .flatten()
    }
}

impl Drop for Reading {
    fn drop(&mut self) {
        // SAFETY: on the thread that read, which is done with it.
        let _ = guarded(|| unsafe { self.reader.cancelReading() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stuck_once_is_no_failure() {
        let tries = Cell::new(0);
        let work = |fails: i32, why: FilmError| {
            tries.set(0);
            twice(|| {
                tries.set(tries.get() + 1);
                if tries.get() > fails { Ok(tries.get()) } else { Err(why.clone()) }
            })
        };
        let stuck = || FilmError::Failed(STUCK.into());
        assert_eq!(work(1, stuck()), Ok(2));
        assert_eq!((work(9, stuck()), tries.get()), (Err(stuck()), 2));
        assert_eq!((work(9, FilmError::Unreadable), tries.get()), (Err(FilmError::Unreadable), 1));
    }

    #[test]
    fn paces() {
        let known = |value, scale| Step { value, scale };
        for (rate, wanted) in [
            (23.976, known(1001, 24000)),
            (24.0, known(1, 24)),
            (25.0, known(1, 25)),
            (29.97, known(1001, 30000)),
            (29.98, known(1001, 30000)),
            (30.0, known(1, 30)),
            (48.0, known(1, 24)),
            (50.0, known(1, 25)),
            (59.94, known(1001, 30000)),
            (60.0, known(1, 30)),
            (100.0, known(1, 25)),
            (120.0, known(1, 30)),
            (240.0, known(1, 30)),
            (15.0, known(1, 30)),
            (12.0, known(1, 24)),
            (10.0, known(1, 30)),
            (1.0, known(1, 24)),
            (0.0, known(1, 30)),
            (f64::NAN, known(1, 30)),
        ] {
            assert_eq!(step(rate, 1.0 / rate), wanted, "{rate}");
        }
        // Shows each frame once, because twice would be more than 30.
        assert_eq!(step(18.0, 1.0 / 18.0), known(100, 1800));
        // The average, the most frames a second there are, and what fits both.
        for (rate, peak, wanted) in [
            // An iPhone in dim light, and one that hardly had to leave out any.
            (27.4, 30.0, known(1, 30)),
            (29.8, 30.0, known(1, 30)),
            (29.8, 29.97, known(1001, 30000)),
            (55.0, 60.0, known(1, 30)),
            (59.0, 59.94, known(1001, 30000)),
            (230.0, 240.0, known(1, 30)),
            // Its clock counts 600 parts of a second, so frames come a little early or late.
            (29.7, 600.0 / 19.0, known(1, 30)),
            (59.5, 600.0 / 9.0, known(1, 30)),
            (22.0, 24.0, known(1, 24)),
            (23.5, 25.0, known(1, 25)),
            // Clocks of milliseconds.
            (23.976, 1000.0 / 41.0, known(1001, 24000)),
            (30.0, 1000.0 / 33.0, known(1, 30)),
            (29.85, 1000.0 / 33.0, known(1, 30)),
            (60.0, 1000.0 / 16.0, known(1, 30)),
            // A single short frame, where something was cut.
            (23.976, 600.0, known(1001, 24000)),
            (27.4, 50.0, known(1, 30)),
            (27.4, 75.0, known(1, 30)),
            (29.5, 100.0, known(1, 30)),
            (28.0, 1000.0 / 21.0, known(1, 30)),
            (28.0, 1000.0 / 35.0, known(1, 30)),
            (55.0, 100.0, known(1, 30)),
            // Screen recorders. Twice twelve would be a pace, but not theirs.
            (42.5, 60.0, known(1, 30)),
            (12.0, 60.0, known(1, 30)),
            (3.0, 60.0, known(1, 30)),
            (31.0, 50.0, known(1, 25)),
            (70.0, 144.0, known(1, 30)),
        ] {
            assert_eq!(step(rate, 1.0 / peak), wanted, "{rate} of {peak}");
        }
        assert!([90.0, 144.0, 165.0, 1000.0].iter().all(|rate| (20.0..=30.5).contains(&step(*rate, 1.0 / rate).rate())));
    }

    #[test]
    fn plans() {
        let plan = |seconds| Plan::new(seconds, 30.0, 1.0 / 30.0);
        let lasts = |seconds| plan(seconds).map(|plan| (plan.frames, plan.fade));
        assert_eq!(lasts(10.0), Ok((300, 30)));
        assert_eq!(lasts(500.0), Ok((1830, 30)));
        assert_eq!(lasts(1.5), Ok((45, 15)));
        assert_eq!(lasts(0.5), Ok((15, 5)));
        assert_eq!(lasts(0.4), Err(FilmError::TooShort));
        assert_eq!(lasts(f64::NAN), Err(FilmError::TooShort));
    }

    #[test]
    fn turned_upright() {
        let natural = CGSize::new(1920.0, 1080.0);
        let quarter = CGAffineTransform { a: 0.0, b: 1.0, c: -1.0, d: 0.0, tx: 1080.0, ty: 0.0 };
        let (way, size) = upright(quarter, natural).unwrap();
        assert_eq!((size, way), (PixelSize::new(1080, 1920), quarter));
        let (way, size) = upright(quarter, CGSize::new(7680.0, 4320.0)).unwrap();
        assert_eq!((size, way.b, way.tx), (PixelSize::new(2160, 3840), 0.5, 2160.0));
        assert_eq!(upright(quarter, CGSize::new(0.0, 0.0)), Err(FilmError::Unreadable));
        assert_eq!(upright(quarter, CGSize::new(f64::NAN, 5.0)), Err(FilmError::Unreadable));
    }

    #[test]
    fn only_the_thread_that_reads_stops_reading() {
        use std::sync::mpsc::channel;
        struct Reader(std::sync::mpsc::Sender<(&'static str, std::thread::ThreadId)>);
        impl Reader {
            fn says(&self, what: &'static str) {
                self.0.send((what, std::thread::current().id())).expect("the test");
            }
        }
        impl Drop for Reader {
            fn drop(&mut self) {
                self.says("stopped");
            }
        }
        let (tell, told) = channel();
        let (go, hangs) = channel::<()>();
        let frames = Frames::from_thread(move || {
            let reader = Reader(tell);
            move || {
                reader.says("asked");
                let _ = hangs.recv();
                reader.says("answered");
                Some(Err(FilmError::Unreadable))
            }
        });
        let frames = frames.expect("a thread");
        let (first, reads) = told.recv().expect("a call");
        assert_eq!(first, "asked");
        let began = Instant::now();
        drop(frames);
        assert!(began.elapsed() < Duration::from_secs(5));
        assert!(told.recv_timeout(Duration::from_millis(200)).is_err());
        drop(go);
        assert_eq!(told.iter().collect::<Vec<_>>(), [("answered", reads), ("stopped", reads)]);
        assert_ne!(reads, std::thread::current().id());
    }
}

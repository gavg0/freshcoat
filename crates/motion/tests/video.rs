//! Every kind of file a user may drop: each gives a right loop or a clear error.

#[path = "film_common/clips.rs"]
mod clips;
#[path = "film_common/mod.rs"]
mod film_common;

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use clips::{Clip, Light};
use film_common::{Folder, Frame, apart, read};
use freshcoat_kit::PixelSize;
use freshcoat_motion::{FilmError, first_frame, loop_from};
use freshcoat_render::Cancel;
use objc2_core_foundation::CGAffineTransform;

/// The app makes one loop at a time. Nine at once wait so long for the one encoder that it looks stuck.
fn turn() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Loop {
    size: (usize, usize),
    /// When each frame comes.
    times: Vec<f64>,
    /// The grey of the middle in each frame.
    greys: Vec<f64>,
    first: Option<Frame>,
}

fn look(file: &Path) -> Loop {
    let mut all = Loop { size: (0, 0), times: Vec::new(), greys: Vec::new(), first: None };
    read(file, |frame| {
        all.size = (frame.width, frame.height);
        all.times.push(frame.seconds);
        all.greys.push(frame.color(0.5, 0.5)[1]);
        all.first.get_or_insert(frame);
        true
    });
    all
}

/// How many tracks of any kind a file has.
fn tracks(file: &Path) -> usize {
    let url = objc2_foundation::NSURL::from_file_path(file).expect("a path");
    // SAFETY: a plain question about a file.
    #[allow(deprecated)]
    unsafe {
        objc2_av_foundation::AVURLAsset::URLAssetWithURL_options(&url, None).tracks().count()
    }
}

/// Makes a loop of the clip and checks what holds for all of them.
fn looped(folder: &Folder, clip: &Clip, name: &str) -> Loop {
    let (video, to) = (folder.file(&format!("{name}.mov")), folder.file(&format!("{name}-loop.mov")));
    clip.write(&video);
    let began = Instant::now();
    loop_from(&video, &to, &Cancel::new(), &|share| assert!((0.0..=1.0).contains(&share))).expect(name);
    let made = look(&to);
    let photo = first_frame(&video).expect(name);
    let first = made.first.as_ref().expect("a frame");
    let (mean, worst) = apart(&photo.bgra, &first.bgra);
    println!(
        "{name}: {} frames, {:?}, first frame {mean:.2} / {worst} off, {:.1} s",
        made.times.len(),
        made.size,
        began.elapsed().as_secs_f64()
    );
    assert_eq!((photo.width, photo.height), made.size);
    assert!(photo.is_srgb());
    assert!(mean < 2.0, "{name}: the first frame is {mean} off");
    assert_eq!(made.times[0], 0.0);
    made
}

/// A value of a BT.709 file as macOS shows it, in sRGB: the file's curve counts as a gamma of 1.961.
fn shown(value: u8) -> f64 {
    let light = (f64::from(value) / 255.0).powf(1.961);
    255.0 * if light <= 0.003_130_8 { light * 12.92 } else { 1.055 * light.powf(1.0 / 2.4) - 0.055 }
}

/// How the corners look upright, and whether the greys count up as the clip's frames do.
fn assert_corners(frame: &Frame, wanted: [[u8; 3]; 4]) {
    for ((across, down), wanted) in [(0.2, 0.1), (0.8, 0.1), (0.2, 0.9), (0.8, 0.9)].into_iter().zip(wanted) {
        let color = frame.color(across, down);
        assert!(
            color.iter().zip(wanted).all(|(is, should)| (is - shown(should)).abs() < 4.0),
            "{color:?} instead of {wanted:?} at {across}, {down}"
        );
    }
}

#[test]
fn rates() {
    let _turn = turn();
    let folder = Folder::new();
    // Rate of the file, of the loop, and how many of the file's frames pass in one of the loop's.
    for (rate, pace, stride) in [(24.0, 24.0, 1), (25.0, 25.0, 1), (30.0, 30.0, 1), (50.0, 25.0, 2), (60.0, 30.0, 2)] {
        for is_hevc in [false, true] {
            let name = format!("{rate}-{is_hevc}");
            let made = looped(&folder, &Clip { is_hevc, ..Clip::new(rate, 4.0) }, &name);
            let length = 3 * pace as usize;
            // Three rounds, to reach eight seconds.
            assert_eq!(made.times.len(), 3 * length, "{name}");
            let wrong = made.times.iter().enumerate().find(|(index, at)| (**at - *index as f64 / pace).abs() > 0.001);
            assert_eq!(wrong, None, "{name}");
            let fade = pace as usize;
            for (index, grey) in made.greys.iter().enumerate() {
                let at = index % length;
                // Before the fade each frame is the one the file has at that very time.
                if at < length - fade {
                    let wanted = shown(Clip::grey((fade + at) * stride));
                    assert!((grey - wanted).abs() < 2.4, "{name}: frame {index} is {grey} instead of {wanted}");
                }
            }
            // No jump: the last frame is nearly the first one of the next round.
            let seam = (made.greys[length - 1] - made.greys[0]).abs();
            assert!(seam < 5.5 * stride as f64 + 3.0, "{name}: {seam}");
        }
    }
}

#[test]
fn upright() {
    let _turn = turn();
    let folder = Folder::new();
    let size = PixelSize::new(320, 192);
    let turned = |a, b, c, d, tx, ty| CGAffineTransform { a, b, c, d, tx, ty };
    let (red, green, blue, white) = ([200, 40, 40], [40, 180, 60], [40, 60, 200], [220, 220, 220]);
    let clip = |turn| Clip { is_hevc: true, size, turn, ..Clip::new(30.0, 2.5) };
    // As an iPhone held upright writes it: a quarter turn clockwise.
    let made = looped(&folder, &clip(turned(0.0, 1.0, -1.0, 0.0, 192.0, 0.0)), "upright");
    assert_eq!(made.size, (192, 320));
    assert_corners(made.first.as_ref().unwrap(), [blue, red, white, green]);
    // Some apps forget to move the turned picture back into view.
    let made = looped(&folder, &clip(turned(0.0, 1.0, -1.0, 0.0, 0.0, 0.0)), "forgotten");
    assert_corners(made.first.as_ref().unwrap(), [blue, red, white, green]);
    let made = looped(&folder, &clip(turned(-1.0, 0.0, 0.0, -1.0, 320.0, 192.0)), "head-over");
    assert_eq!(made.size, (320, 192));
    assert_corners(made.first.as_ref().unwrap(), [white, blue, green, red]);
    let made = looped(&folder, &clip(clips::STRAIGHT), "straight");
    assert_corners(made.first.as_ref().unwrap(), [red, green, blue, white]);
}

#[test]
fn sound_and_a_late_start() {
    let _turn = turn();
    let folder = Folder::new();
    // The sound begins at 0, the picture 0.4 s later.
    let mut clip = Clip { has_sound: true, ..Clip::new(30.0, 3.0) };
    clip.times.iter_mut().for_each(|at| *at += 0.4);
    clip.end = 3.4;
    let made = looped(&folder, &clip, "sound");
    // 102 steps, 30 of them in the fade, four rounds to reach eight seconds.
    assert_eq!(made.times.len(), 288);
    // The fade ends a step before the loop's start, in the video's 18th frame.
    let wanted = shown(Clip::grey(17));
    assert!((made.greys[71] - wanted).abs() < 6.0, "{} instead of {wanted}", made.greys[71]);
    // Black before the picture starts would show in the fade.
    assert!(made.greys.iter().all(|grey| *grey > shown(Clip::grey(0)) - 3.0));
    assert_eq!(tracks(&folder.file("sound-loop.mov")), 1);
}

#[test]
fn uneven_frames() {
    let _turn = turn();
    let folder = Folder::new();
    // A screen recorder: quick while something moves, nothing for half a second, then quick again.
    let mut clip = Clip::new(60.0, 4.0);
    clip.times.retain(|at| !(1.0..1.5).contains(at) && (*at < 2.0 || (at * 60.0).round() as i64 % 3 != 0));
    let shown_at: Vec<f64> = clip.times.clone();
    let made = looped(&folder, &clip, "uneven");
    assert_eq!(made.times.len(), 90 * 3);
    for (at, grey) in made.greys.iter().enumerate().take(60) {
        let seconds = 1.0 + at as f64 / 30.0;
        let index = shown_at.iter().rposition(|time| *time <= seconds + 0.001).expect("a frame");
        let wanted = shown(Clip::grey(index));
        assert!((grey - wanted).abs() < 2.6, "at {seconds}: {grey} instead of {wanted}");
    }
}

#[test]
fn hdr_becomes_sdr() {
    let _turn = turn();
    let folder = Folder::new();
    // What AVAssetImageGenerator gives for these eight greys on macOS 27.
    let hlg = [0.0, 32.0, 61.0, 86.0, 111.0, 144.0, 191.0, 255.0];
    let pq = [0.0, 14.0, 57.0, 128.0, 225.0, 255.0, 255.0, 255.0];
    for (light, name, wanted) in [(Light::Hlg, "hlg", hlg), (Light::Pq, "pq", pq)] {
        let made = looped(&folder, &Clip { is_hevc: true, light, ..Clip::new(30.0, 2.0) }, name);
        let first = made.first.expect("a frame");
        // Freshcoat's sRGB and what macOS makes of the file's tags are the same.
        assert!(apart(&first.bgra, &first.on_screen()).0 < 0.5);
        for (step, wanted) in wanted.into_iter().enumerate() {
            let color = first.color((step as f64 + 0.5) / 8.0, 0.5);
            assert!(color.iter().all(|channel| (channel - wanted).abs() < 3.0), "{name}: {color:?} instead of {wanted}");
        }
    }
}

#[test]
fn short_and_long() {
    let _turn = turn();
    let folder = Folder::new();
    let made = looped(&folder, &Clip::new(30.0, 1.2), "short");
    // 36 frames, a third of them in the fade.
    assert_eq!(made.times.len() % 24, 0);
    assert!(made.times.len() >= 240);
    let clip = Clip { size: PixelSize::new(160, 96), ..Clip::new(10.0, 65.0) };
    let made = looped(&folder, &clip, "long");
    assert_eq!(made.times.len(), 1800);
    // A single frame, and next to nothing.
    for (name, clip) in [("one.mov", Clip { times: vec![0.0], ..Clip::new(30.0, 0.03) }), ("blink.mov", Clip::new(30.0, 0.3))] {
        clip.write(&folder.file(name));
        assert_eq!(loop_from(&folder.file(name), &folder.file("no.mov"), &Cancel::new(), &|_| {}), Err(FilmError::TooShort), "{name}");
    }
}

#[test]
fn large_and_odd_sizes() {
    let _turn = turn();
    let folder = Folder::new();
    // A camera with 5312 pixels, a square of an odd size, and one so small that the hardware may not take it.
    for (name, size, wanted) in [
        ("large", PixelSize::new(5312, 2988), (3840, 2160)),
        ("odd", PixelSize::new(302, 302), (302, 302)),
        ("tiny", PixelSize::new(64, 48), (64, 48)),
    ] {
        let frames = if name == "large" { 0.6 } else { 2.0 };
        let clip = Clip { is_hevc: true, size, ..Clip::new(30.0, frames) };
        assert_eq!(looped(&folder, &clip, name).size, wanted);
    }
}

#[test]
fn broken_files() {
    let _turn = turn();
    let folder = Folder::new();
    let (video, to) = (folder.file("whole.mov"), folder.file("no.mov"));
    Clip { has_sound: true, ..Clip::new(30.0, 6.0) }.write(&video);
    // The same with its index at the start, as from the web: cutting it leaves a file that opens and then ends too soon.
    loop_from(&video, &folder.file("index-first.mov"), &Cancel::new(), &|_| {}).expect("a loop");
    let bytes = std::fs::read(&video).expect("the clip");
    let first = std::fs::read(folder.file("index-first.mov")).expect("the loop");
    let mut holes = bytes.clone();
    holes[bytes.len() / 4..bytes.len() / 2].iter_mut().enumerate().for_each(|(index, byte)| *byte = (index * 31 % 251) as u8);
    let files: [(&str, Vec<u8>); 7] = [
        ("text.mov", b"This is not a video, whatever its name says.".repeat(50)),
        ("empty.mov", Vec::new()),
        ("cut.mov", bytes[..bytes.len() / 2].to_vec()),
        ("cut-early.mov", bytes[..40].to_vec()),
        ("cut-with-index.mov", first[..first.len() / 2].to_vec()),
        ("holes.mov", holes),
        ("noise.mp4", (0..100_000_u32).map(|index| (index.wrapping_mul(2_654_435_761) >> 24) as u8).collect()),
    ];
    for (name, bytes) in files {
        std::fs::write(folder.file(name), bytes).expect("a file");
        let began = Instant::now();
        let made = loop_from(&folder.file(name), &to, &Cancel::new(), &|_| {});
        println!("{name}: {made:?} after {:.2} s", began.elapsed().as_secs_f64());
        // macOS gets twenty seconds. The rest is for the other tests, whose films can come first.
        assert!(began.elapsed().as_secs() < 120);
        // This one makes AVFoundation hang for good, on macOS 27 at least.
        let is_stuck = name == "holes.mov" && matches!(made, Err(FilmError::Failed(_)));
        assert!(is_stuck || made == Err(FilmError::Unreadable), "{name}: {made:?}");
        assert!(!to.exists());
    }
    // Sound and not one frame, as a voice memo.
    Clip { has_sound: true, times: Vec::new(), ..Clip::new(30.0, 3.0) }.write(&folder.file("sound.mov"));
    assert_eq!(loop_from(&folder.file("sound.mov"), &to, &Cancel::new(), &|_| {}), Err(FilmError::Unreadable));
    assert_eq!(loop_from(&folder.file("missing.mov"), &to, &Cancel::new(), &|_| {}), Err(FilmError::Unreadable));
    assert_eq!(loop_from(&folder.0, &to, &Cancel::new(), &|_| {}), Err(FilmError::Unreadable));
    assert_eq!(first_frame(&folder.file("text.mov")).map(|_| ()), Err(FilmError::Unreadable));
    assert!(folder.names().iter().all(|name| !name.starts_with('.')), "{:?}", folder.names());
}

#[test]
fn stopping() {
    let _turn = turn();
    let folder = Folder::new();
    let (video, to) = (folder.file("clip.mov"), folder.file("loop.mov"));
    Clip::new(30.0, 6.0).write(&video);
    let cancel = Cancel::new();
    let stopped = loop_from(&video, &to, &cancel, &|share| {
        if share > 0.3 {
            cancel.cancel();
        }
    });
    assert_eq!(stopped, Err(FilmError::Cancelled));
    assert_eq!(folder.names(), ["clip.mov"]);
}

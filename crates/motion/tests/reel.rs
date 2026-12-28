//! Loops played back a frame at a time.

use freshcoat_kit::{PixelSize, Rect};
use freshcoat_motion::{FilmError, Reel, loop_from, write};
use freshcoat_render::{Cancel, Drawn};

#[path = "film_common/clips.rs"]
#[allow(dead_code)]
mod clips;
mod film_common;
use clips::Clip;
use film_common::{Folder, apart, picture, read};

const ALL: Rect = Rect { x: 0.0, y: 0.0, width: 1.0, height: 1.0 };
const SIZE: PixelSize = PixelSize { width: 320, height: 192 };

/// Which frame of the test film this is: each has a grey of its own.
fn number(frame: &Drawn) -> i64 {
    let grey = f64::from(frame.pixel(frame.width / 2, frame.height / 2)[1]);
    ((grey - 20.0) / 4.0).round() as i64
}

/// Two seconds at 30 frames a second, red on the left and blue on the right, with the frame's number as grey in the middle.
fn film(folder: &Folder) -> std::path::PathBuf {
    let file = folder.file("loop.mov");
    let frame = &mut |index: u32| {
        let grey = 20 + index as u8 * 4;
        Ok(picture(SIZE, |x, _| match x {
            0..80 => [200, 40, 40],
            80..240 => [grey; 3],
            _ => [40, 60, 200],
        }))
    };
    write(&file, SIZE, 50, &Cancel::new(), &|_| {}, frame).expect("a film");
    file
}

#[test]
fn every_frame_in_turn_and_round_again() {
    let folder = Folder::new();
    let mut reel = Reel::open(&film(&folder)).expect("a reel");
    assert_eq!((reel.size(), reel.rate().round()), (SIZE, 30.0));
    assert!((reel.seconds() - 50.0 / 30.0).abs() < 0.001, "{}", reel.seconds());
    // Two and a half rounds, each frame once, the first one right after the last.
    for index in 0..125_i64 {
        let frame = reel.frame(index as f64 / 30.0, SIZE, ALL).expect("a frame").expect("another one");
        assert_eq!((number(&frame), frame.width, frame.height), (index % 50, 320, 192), "{index}");
    }
}

#[test]
fn late_frames_are_left_out_and_the_same_one_comes_only_once() {
    let folder = Folder::new();
    let mut reel = Reel::open(&film(&folder)).expect("a reel");
    let mut at = |index: f64| reel.frame(index / 30.0, SIZE, ALL).expect("a frame").map(|frame| number(&frame));
    assert_eq!(at(0.0), Some(0));
    assert_eq!((at(0.2), at(0.6)), (None, None), "a screen faster than the film");
    assert_eq!((at(1.0), at(9.3), at(9.4)), (Some(1), Some(9), None));
    // Over the end, with nothing in between.
    assert_eq!((at(48.0), at(53.0)), (Some(48), Some(3)));
    // Back, and to somewhere in the middle, as after a pause.
    assert_eq!((at(2.0), at(47.0)), (Some(2), Some(47)));
}

#[test]
fn a_part_of_it_in_its_own_size() {
    let folder = Folder::new();
    let mut reel = Reel::open(&film(&folder)).expect("a reel");
    let near = |frame: &Drawn, x: usize, wanted: [u8; 3]| {
        let [blue, green, red, alpha] = frame.pixel(x, frame.height / 2);
        assert!([red, green, blue].iter().zip(wanted).all(|(is, wanted)| is.abs_diff(wanted) < 8), "{red} {green} {blue}");
        assert_eq!(alpha, 255);
    };
    let small = reel.frame(0.0, PixelSize::new(160, 96), ALL).expect("a frame").expect("one");
    assert_eq!((small.width, small.height), (160, 96));
    near(&small, 20, [200, 40, 40]);
    // The left quarter only, then the right one of the same moment.
    let left = reel.frame(0.0, PixelSize::new(80, 192), Rect::new(0.0, 0.0, 0.25, 1.0)).expect("a frame").expect("one");
    assert_eq!((left.width, left.height), (80, 192));
    near(&left, 5, [200, 40, 40]);
    near(&left, 74, [200, 40, 40]);
    let right = reel.frame(0.0, PixelSize::new(80, 192), Rect::new(0.75, 0.0, 0.25, 1.0)).expect("a frame").expect("one");
    near(&right, 5, [40, 60, 200]);
    // There are no more pixels than these.
    let large = reel.frame(0.0, PixelSize::new(3200, 1920), ALL).expect("a frame").expect("one");
    assert_eq!((large.width, large.height), (320, 192));
}

#[test]
fn an_own_video_has_the_colours_of_its_film() {
    let folder = Folder::new();
    let (video, file) = (folder.file("own.mov"), folder.file("own-loop.mov"));
    Clip::new(25.0, 3.0).write(&video);
    loop_from(&video, &file, &Cancel::new(), &|_| {}).expect("a loop");
    let mut reel = Reel::open(&file).expect("a reel");
    let mut seen = 0;
    read(&file, |frame| {
        let shown = reel.frame(frame.seconds, reel.size(), ALL).expect("a frame").expect("one");
        assert!(apart(&shown.bgra, &frame.bgra).0 < 0.01, "frame {}", frame.index);
        seen += 1;
        seen < 40
    });
    assert_eq!(seen, 40);
}

#[test]
fn what_is_no_film_says_so() {
    let folder = Folder::new();
    let file = folder.file("words.mov");
    assert_eq!(Reel::open(&file).err(), Some(FilmError::Unreadable));
    std::fs::write(&file, "not a film").expect("a file");
    assert_eq!(Reel::open(&file).err(), Some(FilmError::Unreadable));
}

#[test]
fn it_opens_right_before_the_end() {
    let folder = Folder::new();
    let file = film(&folder);
    let seconds = Reel::open(&file).expect("a reel").seconds();
    for before in [0.0, 1e-7, 4e-6, 1e-5, 0.001, 0.005, 0.01] {
        let mut reel = Reel::open(&file).expect("a reel");
        let frame = reel.frame(seconds - before, SIZE, ALL).expect("a frame").expect("one");
        assert!([0, 49].contains(&number(&frame)), "{before} s before the end: {}", number(&frame));
        let next = reel.frame(seconds + 1.0 / 30.0, SIZE, ALL).expect("a frame").expect("one");
        assert_eq!(number(&next), 1, "it goes on from there");
    }
}

#[test]
fn another_file_in_its_place_is_opened_anew() {
    let folder = Folder::new();
    let file = film(&folder);
    let mut reel = Reel::open(&file).expect("a reel");
    reel.frame(0.0, SIZE, ALL).expect("a frame").expect("one");
    let other = folder.file("other.mov");
    let frame = &mut |_| Ok(picture(SIZE, |x, _| [(x % 200) as u8, 180, 60]));
    write(&other, SIZE, 20, &Cancel::new(), &|_| {}, frame).expect("a film");
    std::fs::copy(&other, &file).expect("replaced");
    let smaller = PixelSize::new(160, 96);
    let shown = reel.frame(0.1, smaller, ALL).expect("a frame").expect("one");
    let [blue, green, red, _] = shown.pixel(80, 48);
    assert!(green.abs_diff(180) < 12 && blue.abs_diff(60) < 12, "{red} {green} {blue}");
}

#[test]
fn nothing_goes_on_once_it_was_stopped() {
    let folder = Folder::new();
    let (file, cancel) = (film(&folder), Cancel::new());
    let mut reel = Reel::open_until(&file, &cancel).expect("a reel");
    reel.frame(0.0, SIZE, ALL).expect("a frame").expect("one");
    cancel.cancel();
    assert_eq!(reel.frame(0.5, SIZE, ALL).err(), Some(FilmError::Cancelled));
    assert_eq!(Reel::open_until(&file, &cancel).err(), Some(FilmError::Cancelled));
}

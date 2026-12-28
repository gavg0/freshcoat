use crate::{
    Lab,
    film::{Film, boxed, film, numbers},
};
use freshcoat_kit::movie::{loop_seconds, starts_like_a_video};
use std::fs;

#[test]
fn a_loop_says_how_long_it_is() {
    let folder = Lab::open();
    let file = folder.root.join("a.mov");
    let seconds = |bytes: &[u8]| {
        fs::write(&file, bytes).unwrap();
        loop_seconds(&file)
    };
    assert_eq!(seconds(&film(b"frames")), Some(8.0));
    assert_eq!(seconds(&Film { seconds: 12.5, ..Film::default() }.bytes(b"frames")), Some(12.5));
    for (what, other) in [
        ("sound", Film { kind: b"soun", ..Film::default() }),
        ("H.264", Film { codec: b"avc1", ..Film::default() }),
        ("frames in another file", Film { is_elsewhere: true, ..Film::default() }),
        ("no width", Film { width: 0, ..Film::default() }),
        ("too wide", Film { width: 20_000, ..Film::default() }),
        ("two tracks", Film { tracks: 2, ..Film::default() }),
        ("no track", Film { tracks: 0, ..Film::default() }),
        ("no length", Film { seconds: 0.0, ..Film::default() }),
        ("hours", Film { seconds: 7200.0, ..Film::default() }),
    ] {
        assert_eq!(seconds(&other.bytes(b"frames")), None, "{what}");
    }
    assert_eq!(seconds(&film(b"")), None);
    assert_eq!(loop_seconds(&folder.root), None);
    assert_eq!(loop_seconds(&folder.root.join("nothing.mov")), None);
}

/// The header macOS writes for a loop of `freshcoat_motion`, with its frames cut out.
const REAL: &[u8] = include_bytes!("../data/loop.mov");

#[test]
fn a_loop_macos_wrote_is_one() {
    let folder = Lab::open();
    let file = folder.root.join("a.mov");
    fs::write(&file, REAL).unwrap();
    assert_eq!(loop_seconds(&file), Some(8.0));
}

/// `more` put in at the end of the box that is inside these, whose sizes grow with it.
fn with(way: &[&[u8; 4]], more: &[u8]) -> Vec<u8> {
    fn into(bytes: &[u8], way: &[&[u8; 4]], more: &[u8]) -> Vec<u8> {
        let Some((first, rest)) = way.split_first() else { return [bytes, more].concat() };
        let (mut out, mut left) = (Vec::new(), bytes);
        while !left.is_empty() {
            let size = u32::from_be_bytes(left[..4].try_into().unwrap()) as usize;
            let (this, others) = left.split_at(size);
            out.extend(if this[4..8] == first[..] { boxed(first, &into(&this[8..], rest, more)) } else { this.to_vec() });
            left = others;
        }
        out
    }
    into(REAL, way, more)
}

/// macOS reads sizes of 0 and 1, too, and would find what is behind them.
#[test]
fn nothing_hides_in_a_header() {
    let folder = Lab::open();
    let file = folder.root.join("a.mov");
    let is_loop = |bytes: &[u8]| {
        fs::write(&file, bytes).unwrap();
        loop_seconds(&file).is_some()
    };
    assert!(is_loop(&with(&[b"moov"], &boxed(b"udta", b""))) && is_loop(&with(&[b"moov", b"trak"], &boxed(b"free", b"more"))));
    let elsewhere = boxed(b"url ", &numbers(&[0]));
    let long = [&numbers(&[1])[..], b"free", &numbers(&[0, 16])].concat();
    let to_the_end = [&numbers(&[0])[..], b"free"].concat();
    let dinf: [&[u8; 4]; 4] = [b"moov", b"trak", b"mdia", b"minf"];
    let dref = [&dinf[..], &[b"dinf", b"dref"]].concat();
    for (what, bytes) in [
        ("a movie elsewhere", with(&[b"moov"], &boxed(b"rmra", b""))),
        ("one behind a long size", with(&[b"moov"], &[long.clone(), boxed(b"rmra", b"")].concat())),
        ("one behind a size to the end", with(&[b"moov"], &[to_the_end, boxed(b"rmra", b"")].concat())),
        ("a packed header", with(&[b"moov"], &boxed(b"cmov", b""))),
        ("a second length", with(&[b"moov"], &boxed(b"mvhd", b""))),
        ("a second medium", with(&[b"moov", b"trak"], &boxed(b"mdia", b""))),
        ("a second place", with(&dinf, &boxed(b"dinf", &boxed(b"dref", &[numbers(&[0, 1]), elsewhere.clone()].concat())))),
        ("a place that isn't counted", with(&dref, &elsewhere)),
        ("a place with a long size", with(&dref, &long)),
        ("bytes left over", with(&[b"moov"], b"\0\0\0")),
    ] {
        assert!(!is_loop(&bytes), "{what}");
    }
}

#[test]
fn a_broken_header_is_no_loop_and_no_crash() {
    let folder = Lab::open();
    let file = folder.root.join("a.mov");
    let whole = film(b"frames");
    for length in 0..whole.len() {
        fs::write(&file, &whole[..length]).unwrap();
        assert_eq!(loop_seconds(&file), None, "{length}");
    }
    for index in 0..whole.len() {
        for change in [0xFF, 0x01, 0x80] {
            let mut bytes = whole.clone();
            bytes[index] ^= change;
            fs::write(&file, &bytes).unwrap();
            let _ = loop_seconds(&file);
        }
    }
    // Sizes that lead nowhere, back, or round and round.
    for head in [&numbers(&[1])[..], &numbers(&[0]), &numbers(&[7]), &[0xFF; 4]] {
        for tail in [&[0_u8; 8][..], &[0xFF; 8], b""] {
            fs::write(&file, [head, b"moov", tail].concat()).unwrap();
            assert_eq!(loop_seconds(&file), None);
        }
    }
    fs::write(&file, boxed(b"free", b"").repeat(100_000)).unwrap();
    assert_eq!(loop_seconds(&file), None);
}

#[test]
fn how_videos_begin() {
    assert!(starts_like_a_video(&film(b"x")) && starts_like_a_video(b"\0\0\0\x08wide\0\0"));
    assert!(!starts_like_a_video(b"\0\0\0\x18ftypheic\0\0"));
    assert!(!starts_like_a_video(b"RIFF\0\0\0\0AVI ") && !starts_like_a_video(b"abc") && !starts_like_a_video(b""));
}

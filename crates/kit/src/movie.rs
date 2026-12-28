//! What the header of a video file says, read without macOS: how long it is, and whether it can be a loop of Freshcoat's.
//! The file can come from anyone, so no length in it is believed.

use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

/// More than the header of an hour at 60 frames a second.
const MAX_HEADER: u64 = 32 << 20;
/// Longer than any loop. Freshcoat makes them of 60 seconds at most.
const LONGEST: f64 = 600.0;
const LARGEST: u32 = 8192;

/// How long the loop in this file runs, in seconds. None when it isn't one: loops are HEVC pictures and nothing else, and all
/// of it is in the file itself.
pub fn loop_seconds(file: &Path) -> Option<f32> {
    let header = header(file)?;
    // A file that only points at others, and a header that hides another one.
    if boxes(&header)?.iter().any(|(kind, _)| matches!(kind, b"rmra" | b"cmov")) || !is_loop_track(inside(&header, &[b"trak"])?) {
        return None;
    }
    let seconds = duration(inside(&header, &[b"mvhd"])?)?;
    (seconds > 0.0 && seconds <= LONGEST).then_some(seconds as f32)
}

/// Whether these first bytes of a file are how videos of QuickTime and MPEG-4 begin. Photos from an iPhone begin nearly the same
/// way.
pub fn starts_like_a_video(bytes: &[u8]) -> bool {
    const PHOTOS: [&[u8]; 6] = [b"heic", b"heix", b"heif", b"mif1", b"msf1", b"avif"];
    let is_photo = bytes.get(4..8) == Some(b"ftyp") && bytes.get(8..12).is_some_and(|brand| PHOTOS.contains(&brand));
    !is_photo && matches!(bytes.get(4..8), Some(b"ftyp" | b"moov" | b"mdat" | b"wide" | b"free" | b"skip" | b"pnot"))
}

/// The inside of the file's `moov`.
fn header(file: &Path) -> Option<Vec<u8>> {
    let mut input = File::open(file).ok()?;
    let length = input.metadata().ok()?.len();
    let mut at = 0_u64;
    let mut found = None;
    let mut has_frames = false;
    // A few boxes are all there is at the top. A file of thousands of empty ones isn't a loop.
    for _ in 0..64 {
        if at == length {
            break;
        }
        input.seek(SeekFrom::Start(at)).ok()?;
        let mut head = [0; 16];
        input.read_exact(&mut head[..8]).ok()?;
        let (size, start) = match u32_at(&head, 0)? {
            0 => (length - at, 8),
            1 => {
                input.read_exact(&mut head[8..]).ok()?;
                (u64::from_be_bytes(head[8..].try_into().ok()?), 16)
            }
            size => (u64::from(size), 8),
        };
        let end = at.checked_add(size).filter(|end| size >= start && *end <= length)?;
        match &head[4..8] {
            b"moov" if found.is_none() && size <= MAX_HEADER => {
                let mut bytes = Vec::new();
                input.by_ref().take(size - start).read_to_end(&mut bytes).ok()?;
                found = Some(bytes);
            }
            b"moov" => return None,
            b"mdat" => has_frames |= size > start,
            _ => {}
        }
        at = end;
    }
    found.filter(|_| has_frames && at == length)
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn u64_at(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(bytes.get(at..at.checked_add(8)?)?.try_into().ok()?))
}

/// The boxes in a box. None unless they fill it: macOS would find what is behind the point where this stops. The sizes 0 (to the
/// end) and 1 (a long one follows) are allowed, but no loop has them in its header.
fn boxes(mut bytes: &[u8]) -> Option<Vec<([u8; 4], &[u8])>> {
    let mut found = Vec::new();
    while !bytes.is_empty() {
        let size = usize::try_from(u32_at(bytes, 0)?).ok()?;
        found.push((bytes.get(4..8)?.try_into().ok()?, bytes.get(8..size)?));
        bytes = &bytes[size..];
    }
    Some(found)
}

/// The one box at the end of this way. None when there are two at any step: macOS could take the other one.
fn inside<'a>(bytes: &'a [u8], way: &[&[u8; 4]]) -> Option<&'a [u8]> {
    way.iter().try_fold(bytes, |bytes, wanted| {
        let mut found = boxes(bytes)?.into_iter().filter(|(kind, _)| kind == *wanted);
        found.next().filter(|_| found.next().is_none()).map(|(_, body)| body)
    })
}

fn duration(mvhd: &[u8]) -> Option<f64> {
    let (scale, length) = match mvhd.first()? {
        0 => (u32_at(mvhd, 12)?, u64::from(u32_at(mvhd, 16)?)),
        1 => (u32_at(mvhd, 20)?, u64_at(mvhd, 24)?),
        _ => return None,
    };
    (scale > 0).then(|| length as f64 / f64::from(scale))
}

fn is_loop_track(track: &[u8]) -> bool {
    let sound = || {
        let size =
            inside(track, &[b"tkhd"]).and_then(|head| Some((u32_at(head, head.len().checked_sub(8)?)?, u32_at(head, head.len() - 4)?)));
        // 16.16 fixed point.
        let is_sized = size.is_some_and(|(wide, high)| [wide, high].iter().all(|side| (1..=LARGEST).contains(&(side >> 16))));
        let is_picture = inside(track, &[b"mdia", b"hdlr"])?.get(8..12)? == b"vide";
        let frames = inside(track, &[b"mdia", b"minf", b"stbl", b"stsd"])?;
        let is_hevc = u32_at(frames, 4)? == 1 && matches!(boxes(frames.get(8..)?)?[..], [(kind, _)] if matches!(&kind, b"hvc1" | b"hev1"));
        let places = inside(track, &[b"mdia", b"minf", b"dinf", b"dref"])?;
        // The flag that says: in this file. Without it macOS would go and open another one.
        let (count, places) = (u32_at(places, 4)? as usize, boxes(places.get(8..)?)?);
        let is_own = count > 0 && count == places.len() && places.iter().all(|(_, place)| place.get(3).is_some_and(|flags| flags & 1 == 1));
        Some(is_sized && is_picture && is_hevc && is_own)
    };
    sound().unwrap_or(false)
}

//! Films hold what was drawn: colours, gradients, times.

mod film_common;

use film_common::{Folder, apart, picture, read};
use freshcoat_kit::PixelSize;
use freshcoat_motion::{FilmError, write};
use freshcoat_render::{Bitmap, Cancel, RenderError};

/// A dark sky: from 8 to 40 over the whole height in the steps of eight bits, slowly getting lighter.
fn sky(size: PixelSize, shift: u32) -> Bitmap {
    picture(size, |_, y| {
        let value = 8.0 + 32.0 * f64::from(y) / f64::from(size.height) + f64::from(shift) * 0.05;
        [value.round() as u8, (value * 0.8).round() as u8, (value * 1.6).round() as u8]
    })
}

#[test]
fn colors_stay() {
    let folder = Folder::new();
    let (file, size) = (folder.file("colors.mov"), PixelSize::new(640, 400));
    // Sixteen patches of every hue and brightness.
    let still = picture(size, |x, y| {
        let patch = x / 160 + y / 100 * 4;
        [(patch * 67 % 256) as u8, (patch * 131 % 256) as u8, (patch * 199 % 256) as u8]
    });
    write(&file, size, 4, &Cancel::new(), &|_| {}, &mut |_| Ok(still.clone())).expect("a film");
    read(&file, |frame| {
        assert_eq!((frame.width, frame.height), (640, 400));
        for patch in 0..16 {
            let (across, down) = ((f64::from(patch % 4) + 0.5) / 4.0, (f64::from(patch / 4) + 0.5) / 4.0);
            let wanted = [patch * 67 % 256, patch * 131 % 256, patch * 199 % 256].map(f64::from);
            let is = frame.color(across, down);
            assert!(is.iter().zip(wanted).all(|(is, wanted)| (is - wanted).abs() < 2.0), "{is:?} instead of {wanted:?}");
        }
        let (mean, _) = apart(&still.bgra, &frame.bgra);
        let (shown, _) = apart(&still.bgra, &frame.on_screen());
        println!("frame {}: {mean:.2} off, {shown:.2} on screen", frame.index);
        assert!(mean < 1.0 && shown < 1.0);
        true
    });
}

#[test]
fn dark_gradients_have_no_bands() {
    let folder = Folder::new();
    let (file, size) = (folder.file("sky.mov"), PixelSize::new(1280, 800));
    write(&file, size, 40, &Cancel::new(), &|_| {}, &mut |index| Ok(sky(size, index))).expect("a film");
    read(&file, |frame| {
        let still = sky(size, frame.index as u32);
        let (mean, _) = apart(&still.bgra, &frame.bgra);
        assert!(mean < 0.8, "frame {}: {mean}", frame.index);
        // A band is a step taller than the picture's own: every row stays within a step of what was drawn.
        for row in (0..size.height as usize).step_by(7) {
            let at = (row * size.width as usize + 600) * 4;
            for channel in 0..3 {
                let (is, was) = (frame.bgra[at + channel], still.bgra[at + channel]);
                assert!(is.abs_diff(was) <= 2, "frame {}, row {row}: {is} instead of {was}", frame.index);
            }
        }
        true
    });
}

/// How much room a film of new grain in every frame takes, in shares of what one may take, and how far its first frame is off.
fn grainy(strength: u32) -> (f64, f64) {
    let folder = Folder::new();
    let (file, size) = (folder.file("grain.mov"), PixelSize::new(1280, 800));
    let grain = |x: u32, y: u32, index: u32| {
        (x.wrapping_mul(7919) ^ y.wrapping_mul(104_729) ^ index.wrapping_mul(1_299_709)).wrapping_mul(2_654_435_761) >> 28
    };
    let drawn = |index| picture(size, |x, y| [(100 + grain(x / 3, y / 3, index) * strength / 15) as u8; 3]);
    write(&file, size, 60, &Cancel::new(), &|_| {}, &mut |index| Ok(drawn(index))).expect("a film");
    // 50 MB for sixteen seconds at 3456 × 2234.
    let (bits, most) = (std::fs::metadata(&file).expect("the film").len() as f64 * 8.0, 1280.0 * 800.0 * 60.0 * 0.11);
    let mut off = 0.0;
    read(&file, |frame| {
        off = apart(&drawn(0).bgra, &frame.bgra).0;
        false
    });
    println!("grain of {strength}: {:.2} of what it may take, {off:.2} off", bits / most);
    (bits / most, off)
}

#[test]
fn what_is_restless_gets_less_but_keeps_its_colors() {
    // A fifth more because it is only estimated.
    let (room, off) = grainy(8);
    assert!(room < 1.2 && off < 2.0);
    // With more there is no quality that is good enough and small enough. Then it takes the room.
    let (room, off) = grainy(15);
    assert!(room < 4.0 && off < 2.5);
}

#[test]
fn every_frame_at_its_time() {
    let folder = Folder::new();
    let (file, size) = (folder.file("times.mov"), PixelSize::new(320, 200));
    let shares = std::cell::RefCell::new(Vec::new());
    let grey = |index: u32| (20 + index * 2) as u8;
    write(&file, size, 100, &Cancel::new(), &|share| shares.borrow_mut().push(share), &mut |index| {
        Ok(picture(size, |_, _| [grey(index); 3]))
    })
    .expect("a film");
    let mut count = 0;
    read(&file, |frame| {
        assert!((frame.seconds - frame.index as f64 / 30.0).abs() < 0.0005);
        assert!((frame.color(0.5, 0.5)[0] - f64::from(grey(frame.index as u32))).abs() < 1.1, "frame {}", frame.index);
        count += 1;
        true
    });
    assert_eq!(count, 100);
    let shares = shares.into_inner();
    assert!(shares.is_sorted() && shares.last() == Some(&1.0) && shares.len() == 101);
    // The index comes before the pictures, so the lock screen starts without reading the end first.
    let bytes = std::fs::read(&file).expect("the film");
    let find = |name: &[u8]| bytes.windows(4).position(|four| four == name);
    assert!(find(b"moov") < find(b"mdat"));
    assert_eq!(folder.names(), ["times.mov"]);
}

#[test]
fn what_cant_be_filmed() {
    let folder = Folder::new();
    let (file, size) = (folder.file("no.mov"), PixelSize::new(320, 200));
    let still = picture(size, |_, _| [90; 3]);
    let try_with = |size, count, cancel: &Cancel, frame: &mut dyn FnMut(u32) -> Result<Bitmap, RenderError>| {
        write(&file, size, count, cancel, &|_| {}, frame)
    };
    let odd = try_with(PixelSize::new(321, 200), 3, &Cancel::new(), &mut |_| Ok(still.clone()));
    assert!(matches!(odd, Err(FilmError::Failed(_))));
    let other = try_with(PixelSize::new(640, 400), 3, &Cancel::new(), &mut |_| Ok(still.clone()));
    assert!(matches!(other, Err(FilmError::Failed(_))));
    assert!(matches!(try_with(size, 0, &Cancel::new(), &mut |_| Ok(still.clone())), Err(FilmError::Failed(_))));
    let missing = try_with(size, 3, &Cancel::new(), &mut |_| Err(RenderError::PhotoMissing));
    assert_eq!(missing, Err(FilmError::Failed(RenderError::PhotoMissing.to_string())));
    let cancel = Cancel::new();
    let stopped = try_with(size, 30, &cancel, &mut |index| {
        if index == 10 {
            cancel.cancel();
        }
        Ok(still.clone())
    });
    assert_eq!(stopped, Err(FilmError::Cancelled));
    assert!(folder.names().is_empty(), "{:?}", folder.names());
    // A film that is there stays when the next one of its name fails.
    try_with(size, 3, &Cancel::new(), &mut |_| Ok(still.clone())).expect("a film");
    assert!(try_with(size, 3, &Cancel::new(), &mut |_| Err(RenderError::NoGraphics)).is_err());
    assert_eq!(folder.names(), ["no.mov"]);
}

#[test]
fn one_at_a_time() {
    use std::sync::atomic::{AtomicU32, Ordering};
    let folder = Folder::new();
    let size = PixelSize::new(320, 200);
    let still = picture(size, |_, _| [90; 3]);
    let (running, most) = (AtomicU32::new(0), AtomicU32::new(0));
    std::thread::scope(|scope| {
        for name in ["one.mov", "two.mov", "three.mov"] {
            let (folder, still, running, most) = (&folder, &still, &running, &most);
            scope.spawn(move || {
                write(&folder.file(name), size, 20, &Cancel::new(), &|_| {}, &mut |index| {
                    if index == 0 {
                        most.fetch_max(running.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                    } else if index == 19 {
                        running.fetch_sub(1, Ordering::SeqCst);
                    }
                    Ok(still.clone())
                })
                .expect("a film");
            });
        }
        // Somebody who stops while waiting doesn't wait on.
        let cancel = Cancel::new();
        cancel.cancel();
        let stopped = write(&folder.file("four.mov"), size, 5, &cancel, &|_| {}, &mut |_| Ok(still.clone()));
        assert_eq!(stopped, Err(FilmError::Cancelled));
    });
    assert_eq!(most.into_inner(), 1);
    assert_eq!(folder.names().len(), 3);
}

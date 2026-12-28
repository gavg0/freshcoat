//! On its own, because memory is counted for the whole process.

mod film_common;

use film_common::{Folder, most_memory, picture};
use freshcoat_kit::PixelSize;
use freshcoat_motion::write;
use freshcoat_render::Cancel;

/// A writer holds 300 MB, and threads like this one have nobody who lets go of what macOS leaves to be released later.
#[test]
fn films_let_go_of_their_memory() {
    let folder = Folder::new();
    let size = PixelSize::new(3456, 2234);
    let still = picture(size, |x, y| [(x / 16) as u8, (y / 16) as u8, 90]);
    let mut after = Vec::new();
    for _ in 0..5 {
        write(&folder.file("memory.mov"), size, 6, &Cancel::new(), &|_| {}, &mut |_| Ok(still.clone())).expect("a film");
        after.push(most_memory());
    }
    println!("{after:.0?} MB");
    assert!(after[4] < after[0] + 200.0, "{after:.0?} MB");
}

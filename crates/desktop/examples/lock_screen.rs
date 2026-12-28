//! How things stand with the lock screen that moves on this Mac, printed. It only reads.
//!
//! `cargo run -p freshcoat-desktop --example lock_screen`

use freshcoat_desktop::{RealMac, lock_screen_report};

fn main() {
    assert!(RealMac::claim().is_none(), "only Freshcoat.app may change anything");
    lock_screen_report().iter().for_each(|line| println!("{line}"));
}

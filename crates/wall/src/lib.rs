//! Collections and pictures on a wall, with everything one can do with them: put on, open, name, choose, drag, drop and delete.
//! Home and the Library each have a [`Wall`]. The page decides what hangs where (`hung`), the wall draws it and does the rest.

mod bar;
mod choosing;
mod cover;
mod faces;
mod files;
mod hand;
mod hung;
mod look;
mod look_row;
mod memory;
mod menus;
mod missing;
mod moving;
mod naming;
pub mod offers;
pub mod parts;
mod plan;
mod plays;
mod selection;
mod shelf;
mod sorting;
#[cfg(test)]
mod tests;
mod text;
mod tile;
mod wall;

pub use files::keep_one;
pub use hung::{Bands, GAP, Hung, Rows, near};
pub use memory::Memory;
pub use menus::{Desk, PUT_ON};
pub use missing::{CHOOSE_AGAIN, LastSeen, MISSING, choose_again, last_seen, photo_again};
pub use moving::{Crowd, Moving, Seen, Swap};
pub use plan::Plan;
pub use selection::{Key, LibrarySteps, PictureSelection};
pub use shelf::{Cover, Filter, HUES, Item, Only, Piece, Shelf, hue_title, is_own};
pub use text::Words;
pub use wall::{Did, Face, Sight, Wall};

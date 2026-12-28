//! Shuffle: fresh pictures one by one, to keep or to throw away. And a wall of twelve finishes for one photo.

mod actions;
mod ask;
mod big_look;
mod cells;
mod clock;
mod deal;
mod dock;
mod flow;
mod into;
mod keep_button;
mod keeping;
mod one;
mod paint;
mod photo_page;
mod pickers;
mod touch;
mod tray;
pub mod variations;
mod wall;
mod wall_grid;
mod wall_painter;

pub use deal::{Held, Verdict};
pub use one::ShufflePage;
pub use photo_page::PhotoPage;
pub use wall::{Key, Picker, Sheet, ShuffleWall, TileID, WallTile};
pub use wall_grid::WallGrid;
pub use wall_painter::{Draw, Drawing, PhotoMissing, Picture, Tile, TilePicture, WallPainter};

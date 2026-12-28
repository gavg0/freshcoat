//! Pictures that move on the lock screen: how a recipe moves, and the loops macOS plays there. Everything here blocks.

mod av;
mod film;
mod loops;
mod movement;
mod moves;
mod pace;
mod reel;
mod video;

pub use film::{FRAMES_PER_SECOND, FilmError, SECONDS, write};
pub use loops::Loops;
pub use movement::Movement;
pub use moves::{frame, moves};
pub use reel::Reel;
pub use video::{first_frame, loop_from};

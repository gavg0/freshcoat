//! Newer versions of Freshcoat: asking whether there is one, loading it, proving that it is ours, and changing places with it.
//!
//! The order is what keeps a working app on the Mac at every moment. A new version is loaded into a folder of its own and
//! proven there completely (`proof`). Then both change places in one step (`swap`), the old one stays beside the new one, and a
//! second process (`stand_by`) watches the new one start. If it doesn't, they change places again.
//!
//! On the Mac of somebody who works on Freshcoat, versions also come from a shelf (`shelf`): releases that were here, and builds
//! made by `scripts/local.sh`. They change places in the same way.
//!
//! Nothing here decides that a new version is wanted. Only a click does.

mod copies;
mod load;
mod notes;
mod own;
mod proof;
mod release;
mod shelf;
mod signature;
mod source;
mod stage;
mod stand_by;
mod start_over;
mod swap;
#[cfg(test)]
mod tests;

pub use copies::{all as copies, restore};
pub use load::{NoAnswer, latest};
pub use notes::Line;
pub use own::{Build, Local, ThisCopy, WhyNot, own_build, own_version, this_copy};
pub use proof::{Failure, Ready, Step, prepare};
pub use release::{Release, Version};
pub use shelf::{Choice, Kept, Shelf, switch_to};
pub use source::PAGE;
pub use stand_by::{Came, alive, answer, came_up};
pub use start_over::start_over;

//! The Library: what is on or what you picked, with exactly its settings beside it, and beneath it every collection and
//! picture. What hangs on its wall and what one can do with it is `freshcoat_wall`'s; here is the page around it.

mod arrived;
mod bar;
mod files;
mod heads;
mod layout;
mod page;
mod sections;
mod shown;
mod top;
mod view;

pub use arrived::{announce, begin_collection};
pub use layout::Layout;
pub use page::LibraryPage;
pub use sections::{Mark, Plan, Shelves};
pub use shown::{Shown, What};
pub use top::{Hold, known::Row, stands::Still};

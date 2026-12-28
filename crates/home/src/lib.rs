//! Home: three tools at the top, one of them open and working right there, and under them everything there is on one wall.

mod drops;
mod keys;
pub mod layout;
mod page;
mod pane;
mod row;
#[cfg(test)]
mod tests;
pub mod tools;

pub use page::HomePage;
pub use tools::Tool;

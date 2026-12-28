//! "New collection" on a real library in a temporary folder.
//!
//! gpui's entities need an app, and an app needs the main thread, so this runs its tests itself, one after the other:
//! `cargo test -p freshcoat-styles --test styles -- <part of a name>`.

mod begins;
mod elsewhere;
#[path = "../../../model/tests/model/run.rs"]
mod run;
mod stand;
mod steps;
mod takes;
mod wall;

fn main() {
    run::run("styles", vec![takes::TESTS, steps::TESTS, begins::TESTS, elsewhere::TESTS, wall::TESTS]);
}

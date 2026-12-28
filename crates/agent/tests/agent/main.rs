//! Agents as they come: a process of its own that is started with `--agent` and gets lines, and a library in a temporary
//! folder. `cargo test -p freshcoat-agent --test agent -- <part of a name>`.

mod client;
#[path = "../../../model/tests/model/desk.rs"]
#[allow(dead_code, unused_imports)]
mod desk;
mod door;
mod files;
mod pictures;
#[path = "../../../model/tests/model/run.rs"]
mod run;
mod styles;

use freshcoat_kit::WallpaperFolder;

fn main() {
    if freshcoat_render::answer_try() || freshcoat_agent::answer(&WallpaperFolder::live().root) {
        return;
    }
    run::run("agent", vec![door::TESTS, pictures::TESTS, styles::TESTS, files::TESTS]);
}

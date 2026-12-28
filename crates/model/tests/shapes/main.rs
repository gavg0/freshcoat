//! Shapes and effects from files, in a process of their own: `cargo test -p freshcoat-model --test shapes -- <part of a name>`.

#[path = "../model/desk.rs"]
#[allow(dead_code, unused_imports)]
mod desk;
mod files;
#[path = "../model/run.rs"]
mod run;
mod travel;

fn main() {
    if freshcoat_render::answer_try() {
        return;
    }
    run::run("shapes", vec![files::TESTS, travel::TESTS]);
}

//! The model on a real library in a temporary folder, with a driver that only writes down what it was asked.
//!
//! gpui's entities need an app, and an app needs the main thread, so this runs its tests itself, one after the other:
//! `cargo test -p freshcoat-model --test model -- <part of a name>`.

mod adjust;
mod coming;
mod dark;
mod deleted;
mod desk;
mod dropped;
mod exchange;
#[path = "../../../kit/tests/kit/film.rs"]
mod film;
mod home;
mod images;
mod kept_safe;
mod library;
mod lock_screen;
mod made;
mod ring;
mod run;
mod setting;
mod staying;
mod steps;
mod switch;
mod trial;
mod trying;
mod unsaved;
mod videos;
mod videos_lost;

fn main() {
    run::run(
        "model",
        vec![
            adjust::TESTS,
            coming::TESTS,
            staying::TESTS,
            dark::TESTS,
            deleted::TESTS,
            dropped::TESTS,
            exchange::TESTS,
            home::TESTS,
            kept_safe::TESTS,
            images::TESTS,
            library::TESTS,
            lock_screen::TESTS,
            made::TESTS,
            ring::TESTS,
            setting::TESTS,
            steps::TESTS,
            switch::TESTS,
            trial::TESTS,
            trying::TESTS,
            unsaved::TESTS,
            videos::TESTS,
            videos_lost::TESTS,
        ],
    );
}

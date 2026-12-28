//! The desk of the introduction with a real library in a temporary folder. What it sets is only written down.
//!
//! gpui's entities need an app, and an app needs the main thread, so this runs its tests itself, one after the other:
//! `cargo test -p freshcoat-welcome --test desk -- <part of a name>`.

mod clicks;
mod exactly;
mod mac;
mod setting;
mod stand;
mod switches;

use std::{
    cell::Cell,
    future::Future,
    panic::{AssertUnwindSafe, catch_unwind},
    pin::Pin,
    process::exit,
    rc::Rc,
    task::Poll,
    time::Instant,
};

use gpui::AsyncApp;

pub type Test = (&'static str, fn(AsyncApp) -> Pin<Box<dyn Future<Output = ()>>>);

/// Lists the async functions of a module as tests.
#[macro_export]
macro_rules! tests {
    ($($name:ident),* $(,)?) => {
        pub const TESTS: &[$crate::Test] = &[$((concat!(module_path!(), "::", stringify!($name)), |cx| Box::pin($name(cx)))),*];
    };
}

fn main() {
    let wanted = std::env::args().skip(1).find(|argument| !argument.starts_with('-')).unwrap_or_default();
    // One for each run: it goes at the end, and another run may be in the middle.
    let support = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/lab/welcome-desk");
    let support = support.join(format!("tests-{}", std::process::id()));
    // SAFETY: no other thread is there yet.
    unsafe { std::env::set_var("FRESHCOAT_SUPPORT_DIR", &support) };
    let failed = Rc::new(Cell::new(0));
    gpui_platform::headless().run(move |cx| {
        freshcoat_render::set_up();
        freshcoat_model::init(cx);
        freshcoat_ui::init(cx);
        cx.spawn(async move |cx| {
            let all = [setting::TESTS, exactly::TESTS, switches::TESTS, clicks::TESTS].concat();
            let run: Vec<Test> = all.into_iter().filter(|(name, _)| name.contains(&wanted)).collect();
            println!("\nrunning {} tests", run.len());
            for (name, test) in &run {
                let (mut future, began) = (test(cx.clone()), Instant::now());
                let done = std::future::poll_fn(|context| match catch_unwind(AssertUnwindSafe(|| future.as_mut().poll(context))) {
                    Ok(Poll::Pending) => Poll::Pending,
                    Ok(Poll::Ready(())) => Poll::Ready(true),
                    Err(_) => Poll::Ready(false),
                });
                let word = if done.await { "ok" } else { "FAILED" };
                failed.set(failed.get() + usize::from(word == "FAILED"));
                println!("test {name} ... {word} ({:.1} s)", began.elapsed().as_secs_f32());
            }
            println!("\n{} passed, {} failed", run.len() - failed.get(), failed.get());
            std::fs::remove_dir_all(&support).ok();
            exit(i32::from(failed.get() > 0));
        })
        .detach();
    });
}

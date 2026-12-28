//! The Studio's editor, tray, words and desk. gpui's entities need an app and that needs the main thread, so this runs its
//! tests itself: `cargo test -p freshcoat-studio --test studio -- <part of a name>`.

mod desk;
mod editor;
mod geometry;
mod option;
mod value;
mod waiting;
mod writer;

use std::{
    cell::Cell,
    future::Future,
    panic::{AssertUnwindSafe, catch_unwind},
    pin::Pin,
    process::exit,
    rc::Rc,
    task::Poll,
};

use gpui::AsyncApp;

pub type Test = (&'static str, fn(AsyncApp) -> Pin<Box<dyn Future<Output = ()>>>);

/// Lists the functions of a module as tests: the ones that need an app, then the ones that don't.
#[macro_export]
macro_rules! tests {
    ([$($app:ident),* $(,)?] [$($plain:ident),* $(,)?]) => {
        pub const TESTS: &[$crate::Test] = &[
            $((concat!(module_path!(), "::", stringify!($app)), |cx| Box::pin($app(cx))),)*
            $((concat!(module_path!(), "::", stringify!($plain)), |_| Box::pin(async { $plain() })),)*
        ];
    };
}

fn main() {
    let wanted = std::env::args().skip(1).find(|argument| !argument.starts_with('-')).unwrap_or_default();
    let support = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/lab/studio/tests");
    // SAFETY: no other thread is there yet.
    unsafe { std::env::set_var("FRESHCOAT_SUPPORT_DIR", &support) };
    let failed = Rc::new(Cell::new(0));
    gpui_platform::headless().run(move |cx| {
        freshcoat_render::set_up();
        cx.spawn(async move |cx| {
            let all = [desk::TESTS, editor::TESTS, geometry::TESTS, option::TESTS, value::TESTS, waiting::TESTS, writer::TESTS].concat();
            let run: Vec<Test> = all.into_iter().filter(|(name, _)| name.contains(&wanted)).collect();
            println!("\nrunning {} tests", run.len());
            for (name, test) in &run {
                let mut future = test(cx.clone());
                let done = std::future::poll_fn(|context| match catch_unwind(AssertUnwindSafe(|| future.as_mut().poll(context))) {
                    Ok(Poll::Pending) => Poll::Pending,
                    Ok(Poll::Ready(())) => Poll::Ready(true),
                    Err(_) => Poll::Ready(false),
                });
                let word = if done.await { "ok" } else { "FAILED" };
                failed.set(failed.get() + usize::from(word == "FAILED"));
                println!("test {name} ... {word}");
            }
            println!("\n{} passed, {} failed", run.len() - failed.get(), failed.get());
            std::fs::remove_dir_all(&support).ok();
            exit(i32::from(failed.get() > 0));
        })
        .detach();
    });
}

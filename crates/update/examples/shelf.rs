//! The versions of Freshcoat on this Mac, from the command line: `scripts/local.sh` says what for.
//!
//! `put <app>`         packs an app and keeps it
//! `list`              what is there, and what is installed
//! `use <which>`       changes places: `stable`, `latest`, or a part of a build's name
//! `remove <which>`
//! `copies`            the copies of the library
//! `restore <copy>`    puts one of them in the library's place
//!
//! FRESHCOAT_APP and FRESHCOAT_SUPPORT_DIR name another app and another library than the installed ones.

use std::{
    path::{Path, PathBuf},
    pin::pin,
    process::ExitCode,
    sync::Arc,
    task::{Context, Poll, Wake, Waker},
    thread,
};

use freshcoat_kit::WallpaperFolder;
use freshcoat_update::{Choice, Kept, Shelf, Step, ThisCopy, WhyNot, copies, restore, switch_to};

type Done = Result<String, String>;

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let done = match words.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["put", app] => put(Path::new(app)),
        ["list"] => list(),
        ["use", which] => switch(which),
        ["remove", which] => find(which).map(|kept| {
            shelf().remove(&kept);
            format!("{} is gone", kept.build)
        }),
        ["copies"] => Ok(copies(&library()).join("\n")),
        ["restore", copy] => restore(&library(), copy, &app()).map(|()| format!("back to {copy}")).map_err(|error| error.to_string()),
        _ => Err("put <app> | list | use <which> | remove <which> | copies | restore <copy>".into()),
    };
    match done {
        Ok(said) => {
            println!("{said}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn app() -> PathBuf {
    std::env::var_os("FRESHCOAT_APP").map_or("/Applications/Freshcoat.app".into(), PathBuf::from)
}

fn library() -> PathBuf {
    WallpaperFolder::live().root
}

fn shelf() -> Shelf {
    Shelf::of(&library())
}

fn installed() -> Result<ThisCopy, String> {
    let app = app();
    ThisCopy::installed(&app).map_err(|why| match why {
        WhyNot::Elsewhere => format!("{} isn't there. Install a release first.", app.display()),
        WhyNot::Locked => format!("{} belongs to somebody else", app.display()),
        _ => format!("{} isn't signed with the certificate of the releases, so nothing can take its place", app.display()),
    })
}

fn put(app: &Path) -> Done {
    let kept = shelf().put(app, &installed()?).map_err(|failure| failure.to_string())?;
    Ok(format!("{} is on the shelf", kept.build))
}

fn list() -> Done {
    let own = installed()?.build();
    let mut lines: Vec<String> = shelf().all().iter().map(|kept| line(kept, kept.build == own)).collect();
    if !shelf().all().iter().any(|kept| kept.build == own) {
        lines.insert(0, line(&Kept::made_up(own), true));
    }
    Ok(lines.join("\n"))
}

fn line(kept: &Kept, is_on: bool) -> String {
    let what = kept.build.local.as_ref().map_or("release".into(), |local| format!("built {}", local.built));
    format!("{} {:<44} {what}", if is_on { "*" } else { " " }, kept.build.to_string())
}

fn find(which: &str) -> Result<Kept, String> {
    let all = shelf().all();
    let mut found = all.into_iter().filter(|kept| match which {
        "latest" => kept.build.local.is_some(),
        _ => kept.name().contains(which) || kept.build.to_string().contains(which),
    });
    found.next().ok_or_else(|| format!("there is no \"{which}\" on the shelf"))
}

fn switch(which: &str) -> Done {
    let choice = if which == "stable" { Choice::Stable } else { Choice::Local(find(which)?) };
    let copy = installed()?;
    let own = copy.build();
    if matches!(&choice, Choice::Local(kept) if kept.build == own) {
        return Ok(format!("{own} is what runs"));
    }
    let tell = |step| {
        if step == Step::Checking {
            eprintln!("checking it");
        }
    };
    let ready = wait(switch_to(choice, copy, &library(), tell)).map_err(|failure| failure.to_string())?;
    let to = ready.build().to_string();
    match ready.switch_from_outside(&library()) {
        Ok(true) => Ok(format!("{to} is up")),
        Ok(false) => Err(format!("{to} didn't start, so {own} is back")),
        Err(failure) => Err(failure.to_string()),
    }
}

struct Unpark(thread::Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

fn wait<T>(work: impl Future<Output = T>) -> T {
    let waker = Waker::from(Arc::new(Unpark(thread::current())));
    let mut work = pin!(work);
    loop {
        if let Poll::Ready(done) = work.as_mut().poll(&mut Context::from_waker(&waker)) {
            return done;
        }
        thread::park();
    }
}

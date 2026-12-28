//! The first try of a file, in a process of its own. A command that hangs can't be called back from the graphics chip, but when
//! the process that sent it ends, macOS takes it away within half a second.

use std::io::{Read, Write};
use std::os::unix::process::parent_id;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{
    Mutex, PoisonError,
    atomic::{AtomicBool, Ordering},
};
use std::thread;
use std::time::{Duration, Instant};

use freshcoat_kit::{Mistake, OwnFile};

use super::{Tried, tried};
use crate::{Cancel, WallpaperRenderer};

/// `freshcoat --try-shape <id>`, the text on stdin, the answer as JSON on stdout.
pub const TRY: &str = "--try-shape";
/// Most are through in a quarter of a second. The compiler takes most of it when the Mac is busy.
const PATIENCE: Duration = Duration::from_secs(12);

/// This program has called `answer`, so it can be started once more to try a file.
static ANSWERS: AtomicBool = AtomicBool::new(false);

/// Called first in `main`. True when this process was only started to try a file, and has.
pub fn answer() -> bool {
    let mut arguments = std::env::args().skip(1);
    if arguments.next().as_deref() != Some(TRY) {
        ANSWERS.store(true, Ordering::Relaxed);
        return false;
    }
    end_in_time(parent_id());
    let id = arguments.next().unwrap_or_default();
    let mut bytes = Vec::new();
    let _ = std::io::stdin().take(OwnFile::MOST_BYTES as u64 + 1).read_to_end(&mut bytes);
    let tried = tried(&WallpaperRenderer::default(), &id, &String::from_utf8_lossy(&bytes));
    let _ = std::io::stdout().write_all(&serde_json::to_vec(&tried).unwrap_or_default());
    true
}

/// Who started this process ends it when it hangs, unless they are gone themselves.
fn end_in_time(parent: u32) {
    thread::spawn(move || {
        let until = Instant::now() + PATIENCE + Duration::from_secs(3);
        while Instant::now() < until && parent != 1 && parent_id() == parent {
            thread::sleep(Duration::from_millis(100));
        }
        // SAFETY: nothing here is needed any more. What would tidy up could wait for the graphics chip.
        unsafe { libc::_exit(1) }
    });
}

/// In a process of its own where there is one, which is everywhere but in tests. Blocks for as long as it takes, and until the
/// one before is through: a second one would only make both slower. Cancelled, it ends at once.
pub fn try_shape(id: &str, text: &str, cancel: &Cancel) -> Tried {
    static ONE: Mutex<()> = Mutex::new(());
    // Most mistakes are found without drawing.
    if let Err(mistakes) = OwnFile::read(id, text) {
        return Tried::failed(mistakes);
    }
    match std::env::current_exe().ok().filter(|_| ANSWERS.load(Ordering::Relaxed)) {
        Some(program) => {
            let _mine = ONE.lock().unwrap_or_else(PoisonError::into_inner);
            tried_elsewhere(&program, id, text, cancel)
        }
        None => tried(&WallpaperRenderer::shared(), id, text),
    }
}

/// `program` has to call `answer` before anything else.
pub fn tried_elsewhere(program: &Path, id: &str, text: &str, cancel: &Cancel) -> Tried {
    waited_for(Command::new(program).args([TRY, id]), text, PATIENCE, cancel)
}

fn waited_for(command: &mut Command, text: &str, patience: Duration, cancel: &Cancel) -> Tried {
    let failed = |says: &str| Tried::failed(vec![Mistake::whole(says)]);
    if cancel.is_cancelled() {
        return failed("It wasn't tried.");
    }
    let started = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let Ok(mut child) = started else { return failed("It couldn't be tried: Freshcoat can't start its own program.") };
    if let Some(mut stdin) = child.stdin.take() {
        let text = text.to_owned();
        // One that hangs doesn't read, and one that has ended doesn't either.
        thread::spawn(move || _ = stdin.write_all(text.as_bytes()));
    }
    let answer = child.stdout.take().map(|stdout| {
        thread::spawn(move || {
            let mut answer = Vec::new();
            let _ = stdout.take(256 * 1024).read_to_end(&mut answer);
            answer
        })
    });
    let until = Instant::now() + patience;
    let is_in_time = loop {
        match child.try_wait() {
            Ok(Some(_)) => break true,
            Ok(None) if Instant::now() < until && !cancel.is_cancelled() => thread::sleep(Duration::from_millis(8)),
            _ => break false,
        }
    };
    if !is_in_time {
        let _ = child.kill();
        let _ = child.wait();
        return failed("It took too long to try it. Make its loops shorter, or the file.");
    }
    let answer = answer.and_then(|answer| answer.join().ok()).unwrap_or_default();
    serde_json::from_slice(&answer).unwrap_or_else(|_| failed("The graphics chip gave up on it. Make it simpler."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_that_hangs_is_stopped() {
        let started = Instant::now();
        // More than fits into a pipe that nobody reads.
        let text = " ".repeat(1 << 20);
        let tried = waited_for(Command::new("/bin/sleep").arg("60"), &text, Duration::from_millis(200), &Cancel::new());
        assert!(!tried.works() && tried.mistakes[0].says.contains("too long"));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn one_nobody_waits_for_is_stopped() {
        let (started, cancel) = (Instant::now(), Cancel::new());
        let other = cancel.clone();
        let later = thread::spawn(move || {
            thread::sleep(Duration::from_millis(100));
            other.cancel();
        });
        assert!(!waited_for(Command::new("/bin/sleep").arg("60"), "", Duration::from_secs(60), &cancel).works());
        assert!(started.elapsed() < Duration::from_secs(5));
        later.join().unwrap();
        assert_eq!(waited_for(&mut Command::new("/not/there"), "", PATIENCE, &cancel).mistakes[0].says, "It wasn't tried.");
    }

    #[test]
    fn one_that_says_nonsense_or_nothing_counts_as_failed() {
        for command in [&mut Command::new("/bin/echo"), &mut Command::new("/usr/bin/false"), &mut Command::new("/not/there")] {
            assert!(!waited_for(command.arg("{}x"), "text", Duration::from_secs(5), &Cancel::new()).works());
        }
    }
}

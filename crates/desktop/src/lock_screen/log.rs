//! `live/app.log` and macOS's log: the app's side of what happened, one line each.

use std::{
    ffi::{CStr, CString, c_void},
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock, PoisonError},
};

use super::PROVIDER;

pub(crate) struct Log {
    /// None says nothing at all.
    file: Option<PathBuf>,
    turn: Mutex<()>,
    /// Tests leave macOS's log alone.
    is_system: bool,
}

impl Log {
    const LIMIT: u64 = 1_048_576;

    pub fn new(library: &Path, is_system: bool) -> Self {
        Self { file: Some(library.join("live/app.log")), turn: Mutex::new(()), is_system }
    }

    pub fn none() -> Self {
        Self { file: None, turn: Mutex::new(()), is_system: false }
    }

    pub fn say(&self, line: impl AsRef<str>) {
        let line = line.as_ref();
        if self.is_system {
            to_system(line);
        }
        let _turn = self.turn.lock().unwrap_or_else(PoisonError::into_inner);
        // A log that can't be written changes nothing for anybody.
        self.write(line, Self::LIMIT).ok();
    }

    fn write(&self, line: &str, limit: u64) -> std::io::Result<()> {
        let Some(file) = &self.file else { return Ok(()) };
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        if fs::metadata(file).is_ok_and(|about| about.len() >= limit) {
            fs::rename(file, file.with_extension("log.1"))?;
        }
        let now = jiff::tz::TimeZone::system().to_datetime(jiff::Timestamp::now()).strftime("%Y-%m-%d %H:%M:%S%.3f").to_string();
        let mut file = OpenOptions::new().create(true).append(true).open(file)?;
        file.write_all(format!("{now} {}\n", line.replace('\n', " ")).as_bytes())
    }
}

#[repr(C)]
struct OsLog(c_void);

unsafe extern "C" {
    static __dso_handle: c_void;
    fn os_log_create(subsystem: *const i8, category: *const i8) -> *mut OsLog;
    fn _os_log_impl(library: *const c_void, log: *mut OsLog, kind: u8, format: *const i8, values: *const u8, size: u32);
}

/// macOS reads the format out of the program's own file later, so it has to be in the section made for that.
#[unsafe(link_section = "__TEXT,__oslogstring,cstring_literals")]
static FORMAT: [u8; 11] = *b"%{public}s\0";

fn to_system(line: &str) {
    static LOG: OnceLock<usize> = OnceLock::new();
    let create = |subsystem: &CStr, category: &CStr| {
        // SAFETY: both are C strings, and the log is never let go of.
        unsafe { os_log_create(subsystem.as_ptr(), category.as_ptr()) as usize }
    };
    let log = *LOG.get_or_init(|| create(&CString::new(PROVIDER).unwrap_or_default(), c"app")) as *mut OsLog;
    let Ok(line) = CString::new(line.replace('\0', " ")) else { return };
    // What clang makes of `os_log(log, "%{public}s", line)`: something that isn't a plain number, one value, public text, 8 bytes.
    let mut values = [0_u8; 12];
    values[..4].copy_from_slice(&[0x02, 0x01, 0x22, 0x08]);
    values[4..].copy_from_slice(&(line.as_ptr() as usize).to_ne_bytes());
    // SAFETY: the text lives until the call is over, and it copies what it needs.
    unsafe { _os_log_impl(&raw const __dso_handle, log, 0, FORMAT.as_ptr().cast(), values.as_ptr(), values.len() as u32) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::scratch;

    #[test]
    fn it_starts_over_when_it_is_full_and_keeps_the_last_one() {
        let folder = scratch("log");
        let log = Log::new(&folder, false);
        log.say("one\nline");
        let first = fs::read_to_string(folder.join("live/app.log")).unwrap();
        assert!(first.ends_with(" one line\n"), "{first}");
        log.write("two", 10).unwrap();
        log.write("three", 1000).unwrap();
        let read = |name: &str| fs::read_to_string(folder.join("live").join(name)).unwrap();
        assert_eq!(read("app.log.1"), first);
        assert_eq!(read("app.log").lines().count(), 2);
        fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn macos_takes_a_line() {
        to_system("a line from Freshcoat's tests");
    }
}

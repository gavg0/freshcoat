//! This Mac's wallpaper agent, its store, and Freshcoat's extension.

use std::{
    any::Any,
    ffi::{CString, c_char, c_int},
    fs, io,
    io::Write,
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Mutex, PoisonError},
    time::{Duration, SystemTime},
};

use block2::{Block, RcBlock};
use dispatch2::DispatchQueue;
use freshcoat_kit::WallpaperFolder;
use objc2_core_foundation::{CFRetained, CFType};
use objc2_core_graphics::{CGDisplayIsAsleep, CGMainDisplayID, CGSessionCopyCurrentDictionary};
use objc2_foundation::NSBundle;

use super::{
    PROVIDER,
    agent::{Agent, Desktops, Mark},
    hand_over::short,
    pluginkit::{PluginKit, copies_known, run},
    refusal::LockScreenRefusal,
    scene::Scene,
    store::Store,
    watch::Report,
};
use crate::{
    Rest,
    displays::connected_displays,
    events::Waking,
    plist::{self, Value},
    power::{is_on_battery, mac_rests},
    real::RealMac,
    spaces::{FrontSpace, file_name},
    timer::Delay,
};

const SCENE: &str = "scene";
const STATE: &str = "state";
const AGENT: &str = "/System/Library/CoreServices/WallpaperAgent.app/Contents/MacOS/WallpaperAgent";
const EXTENSION: &str = "/FreshcoatLive.appex/Contents/MacOS/FreshcoatLive";

unsafe extern "C" {
    fn notify_post(name: *const c_char) -> u32;
    fn notify_register_check(name: *const c_char, token: *mut c_int) -> u32;
    fn notify_register_dispatch(name: *const c_char, token: *mut c_int, queue: &DispatchQueue, heard: &Block<dyn Fn(c_int)>) -> u32;
    fn notify_get_state(token: c_int, state: *mut u64) -> u32;
    fn notify_cancel(token: c_int) -> u32;
}

/// What a notification between Freshcoat and its extension is called.
fn call(what: &str) -> CString {
    CString::new(format!("{PROVIDER}.{what}")).unwrap_or_default()
}

/// A place in macOS's list of notifications, given back when dropped.
struct Token(c_int);

impl Token {
    fn new(register: impl FnOnce(*mut c_int) -> u32) -> Option<Self> {
        let mut token = 0;
        (register(&mut token) == 0).then_some(Self(token))
    }

    fn state(&self) -> u64 {
        let mut state = 0;
        // SAFETY: the token is ours until it is dropped.
        let is_read = unsafe { notify_get_state(self.0, &mut state) } == 0;
        if is_read { state } else { 0 }
    }
}

impl Drop for Token {
    fn drop(&mut self) {
        // SAFETY: as above.
        unsafe { notify_cancel(self.0) };
    }
}

/// While it is held macOS keeps what the extension said last.
fn state_token() -> Option<Token> {
    // SAFETY: a C string and a place for the token.
    Token::new(|token| unsafe { notify_register_check(call(STATE).as_ptr(), token) })
}

pub(super) struct RealAgent {
    _mac: RealMac,
    app: PathBuf,
    is_installed: bool,
    version: String,
    /// When it was built or copied, in seconds since 1970. Several builds can have one version.
    build: i64,
    store: PathBuf,
    state: Option<Token>,
    /// The extension's process, found last.
    process: Mutex<Option<i32>>,
}

fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_default()
}

fn store_file() -> PathBuf {
    home().join("Library/Application Support/com.apple.wallpaper/Store/Index.plist")
}

fn extension_in(app: &Path) -> PathBuf {
    app.join("Contents/Extensions/FreshcoatLive.appex")
}

/// The one `pluginkit` names. It never says the build.
fn version_of(extension: &Path) -> Option<String> {
    let info = fs::read(extension.join("Contents/Info.plist")).ok()?;
    Some(plist::parse(&info)?.dict()?.get("CFBundleShortVersionString")?.text()?.to_owned())
}

/// Whether macOS runs an extension from here for good, and the extension may read the library.
fn is_in_place(app: &Path, library: &Path, home: &Path) -> bool {
    let is_put = app.parent().is_some_and(|parent| parent == Path::new("/Applications") || parent == home.join("Applications"));
    is_put && library == home.join("Library/Application Support").join(RealMac::NAME)
}

impl RealAgent {
    pub fn new(mac: RealMac, folder: &WallpaperFolder) -> Self {
        let app = PathBuf::from(NSBundle::mainBundle().bundlePath().to_string());
        let extension = extension_in(&app);
        Self {
            _mac: mac,
            is_installed: extension.is_dir() && is_in_place(&app, &folder.root, &home()),
            version: version_of(&extension).unwrap_or_default(),
            build: fs::metadata(extension.join("Contents/MacOS/FreshcoatLive")).map_or(0, |about| about.mtime()),
            app,
            store: store_file(),
            state: state_token(),
            process: Mutex::default(),
        }
    }
}

fn path_of(process: i32) -> Option<String> {
    let mut path = [0_u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: the size is the buffer's.
    let length = unsafe { libc::proc_pidpath(process, path.as_mut_ptr().cast(), path.len() as u32) };
    let length = usize::try_from(length).ok().filter(|length| *length > 0)?;
    Some(String::from_utf8_lossy(path.get(..length)?).into_owned())
}

fn is_mine(process: i32) -> bool {
    let mut about = std::mem::MaybeUninit::<libc::proc_bsdinfo>::uninit();
    let size = size_of::<libc::proc_bsdinfo>() as c_int;
    // SAFETY: the size is the buffer's, and it is only read when all of it was written.
    unsafe {
        libc::proc_pidinfo(process, libc::PROC_PIDTBSDINFO, 0, about.as_mut_ptr().cast(), size) == size
            && about.assume_init().pbi_uid == libc::getuid()
    }
}

/// This user's processes with such a program.
fn processes(is_it: impl Fn(&str) -> bool) -> Vec<i32> {
    // SAFETY: without a buffer it only counts.
    let count = usize::try_from(unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) }).unwrap_or_default();
    let mut ids = vec![0_i32; count + 64];
    // SAFETY: the size is the buffer's, in bytes.
    let count = unsafe { libc::proc_listallpids(ids.as_mut_ptr().cast(), (ids.len() * size_of::<i32>()) as c_int) };
    ids.truncate(usize::try_from(count).unwrap_or_default());
    ids.retain(|id| *id > 0 && path_of(*id).is_some_and(|path| is_it(&path)) && is_mine(*id));
    ids
}

fn is_extension(path: &str) -> bool {
    path.ends_with(EXTENSION)
}

/// Asked to go, then made to. A suspended process never hears that it was asked.
fn end_all(is_it: impl Fn(&str) -> bool) {
    let ids = processes(&is_it);
    let tell = |signal: c_int| {
        for id in ids.iter().filter(|id| path_of(**id).is_some_and(|path| is_it(&path))) {
            // SAFETY: a process of this user that was just looked up by its program.
            unsafe { libc::kill(*id, signal) };
        }
    };
    tell(libc::SIGTERM);
    for _ in 0..40 {
        if ids.iter().all(|id| path_of(*id).is_none_or(|path| !is_it(&path))) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    tell(libc::SIGKILL);
}

fn read_mark(file: &Path) -> Option<Mark> {
    let about = fs::metadata(file).ok()?;
    Some((about.mtime(), about.mtime_nsec(), about.ino()))
}

/// In one step, never readable for more than it was before, and on the disk before it takes the old one's place. False, and
/// nothing happens, when the file isn't `before` any more.
fn replace(file: &Path, before: &[u8], bytes: &[u8]) -> io::Result<bool> {
    let mode = fs::metadata(file)?.permissions().mode();
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let beside = file.with_file_name(format!(".{name}.freshcoat-{}", std::process::id()));
    // Left behind by a crash, with permissions of its own.
    fs::remove_file(&beside).ok();
    let write = || {
        let mut new = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&beside)?;
        new.write_all(bytes)?;
        new.set_permissions(fs::Permissions::from_mode(mode & 0o777))?;
        new.sync_all()?;
        // Writing it out takes long enough for the agent to change its own.
        if fs::read(file)? != before {
            return Ok(false);
        }
        fs::rename(&beside, file).map(|()| true)
    };
    let done = write();
    if !matches!(done, Ok(true)) {
        fs::remove_file(&beside).ok();
    }
    done
}

/// macOS's `CLOCK_MONOTONIC` goes on during sleep: whatever was missing for a second would be missing for a night.
fn time_awake() -> f64 {
    let mut time = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: a place for the answer.
    unsafe { libc::clock_gettime(libc::CLOCK_UPTIME_RAW, &mut time) };
    time.tv_sec as f64 + time.tv_nsec as f64 / 1e9
}

fn is_session_in_front() -> bool {
    let Some(session) = CGSessionCopyCurrentDictionary() else { return false };
    let any: &CFType = CFRetained::as_ref(&session);
    let session = Value::from_object(any.as_ref());
    session.as_ref().and_then(Value::dict).and_then(|session| session.get("kCGSSessionOnConsoleKey")?.bool()).unwrap_or(false)
}

impl Agent for RealAgent {
    fn is_installed(&self) -> bool {
        self.is_installed
    }

    fn version(&self) -> String {
        if self.version.is_empty() { String::new() } else { format!("{} ({})", self.version, self.build) }
    }

    fn register(&self, afresh: bool) -> Result<(), LockScreenRefusal> {
        let extension = extension_in(&self.app);
        let kit = PluginKit { app: &self.app, extension: &extension, version: &self.version, run: &run, pause: &std::thread::sleep };
        kit.register(afresh)
    }

    fn store_mark(&self) -> Option<Mark> {
        read_mark(&self.store)
    }

    fn read_store(&self) -> io::Result<Vec<u8>> {
        fs::read(&self.store)
    }

    fn write_store(&self, before: &[u8], bytes: &[u8]) -> io::Result<bool> {
        replace(&self.store, before, bytes)
    }

    fn end(&self, extension_too: bool) {
        if extension_too {
            end_all(is_extension);
        }
        end_all(|path| path == AGENT);
    }

    fn pause(&self, wait: Duration) {
        std::thread::sleep(wait);
    }

    fn process(&self) -> Option<i32> {
        let mut known = self.process.lock().unwrap_or_else(PoisonError::into_inner);
        let is_there = known.is_some_and(|id| path_of(id).is_some_and(|path| is_extension(&path)));
        if !is_there {
            *known = processes(is_extension).into_iter().max();
        }
        *known
    }

    fn report(&self) -> u64 {
        self.state.as_ref().map_or(0, Token::state)
    }

    fn post(&self) {
        // SAFETY: a C string.
        unsafe { notify_post(call(SCENE).as_ptr()) };
    }

    fn is_awake(&self) -> bool {
        !CGDisplayIsAsleep(CGMainDisplayID()) && is_session_in_front()
    }

    fn rest(&self) -> Option<Rest> {
        mac_rests()
    }

    fn is_on_battery(&self) -> bool {
        is_on_battery()
    }

    fn desktops(&self, display: &str) -> Desktops {
        FrontSpace::desktops(display)
    }

    fn now(&self) -> f64 {
        time_awake()
    }

    fn date(&self) -> f64 {
        SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0.0, |since| since.as_secs_f64())
    }

    fn alarm(&self, wait: f64, ring: Rc<dyn Fn()>) -> Box<dyn Any> {
        Box::new(Delay::new(Duration::try_from_secs_f64(wait).unwrap_or(Duration::from_secs(60)), move || ring()))
    }

    fn watch(&self, heard: Rc<dyn Fn()>, woke: Rc<dyn Fn()>) -> Box<dyn Any> {
        let block = RcBlock::new(move |_: c_int| heard());
        // SAFETY: it copies the block, and calls it on the main queue, where it was made.
        let ear = Token::new(|token| unsafe { notify_register_dispatch(call(STATE).as_ptr(), token, DispatchQueue::main(), &block) });
        Box::new((ear, Waking::new(woke)))
    }
}

/// The video of the moving landscape a display shows, where it shows one. It may not be downloaded. Only reads, so any process
/// may ask.
pub fn moving_landscape(display: &str) -> Option<PathBuf> {
    let store = Store::read(&fs::read(store_file()).ok()?)?;
    let id = store.landscape(FrontSpace::desktops(display).front.as_deref(), display)?;
    Some(home().join("Library/Application Support/com.apple.wallpaper/aerials/videos").join(format!("{id}.mov")))
}

/// How things stand on this Mac, in lines for a person to read. Only reads, so any process may ask. On the main thread, and it
/// blocks until `pluginkit` answers, up to 20 seconds: for tools, not for the app.
pub fn lock_screen_report() -> Vec<String> {
    let mut lines = Vec::new();
    let store = fs::read(store_file()).ok().and_then(|bytes| Store::read(&bytes));
    if store.is_none() {
        lines.push("macOS's wallpaper settings can't be read".to_owned());
    }
    let scene = Scene::load(&WallpaperFolder::live());
    for display in connected_displays() {
        let desktops = FrontSpace::desktops(&display.id);
        let choice = |space: Option<&str>| {
            let chosen = store.as_ref().and_then(|store| store.chosen(space, &display.id));
            chosen.map_or("nothing".to_owned(), |chosen| chosen.provider)
        };
        lines.push(format!("{} ({}): {}", display.name, short(&display.id), choice(desktops.front.as_deref())));
        for space in desktops.all.iter().filter(|space| Some(*space) != desktops.front.as_ref()) {
            lines.push(format!("  Space {}: {}", short(space), choice(Some(space))));
        }
        if let Some(entry) = scene.as_ref().and_then(|scene| scene.on(&display.id)) {
            let film = entry.film.as_deref().map_or("no loop".to_owned(), file_name);
            lines.push(format!("  in the scene: {}, {film}", entry.name()));
        }
    }
    lines.push(match &scene {
        Some(scene) => format!("scene: revision {}, {} displays", scene.revision, scene.displays.len()),
        None => "scene: none yet".to_owned(),
    });
    lines.extend(copies_known(&run));
    let running = processes(is_extension);
    if running.is_empty() {
        lines.push("extension: not running".to_owned());
    }
    lines.extend(running.iter().map(|id| format!("extension: process {id}, {}", path_of(*id).unwrap_or_default())));
    let Report { revision, surfaces, playing, problem, layout } = Report::read(state_token().map_or(0, |token| token.state()));
    lines.push(format!("it said last: revision {revision}, {surfaces} surfaces, {playing} playing, problem {problem} (layout {layout})"));
    // People paste this into public issues, and a home folder carries their name.
    let home = home().display().to_string();
    lines.into_iter().map(|line| line.replace(&home, "~")).collect()
}

#[cfg(test)]
#[path = "../tests/lock_screen_real.rs"]
mod tests;

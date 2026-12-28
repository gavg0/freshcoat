//! A wallpaper agent, its store and Freshcoat's extension, all of it made up.

use std::{
    any::Any,
    io,
    sync::{Mutex, MutexGuard},
    time::Duration,
};

use objc2_foundation::NSPropertyListFormat;

pub use super::records::*;
use super::{agent::Desktops, *};
use crate::plist::{self, Dict, Value};

struct Mac {
    /// What the agent has in memory.
    memory: Dict,
    file: Vec<u8>,
    writes: i64,
    /// Memory that isn't in the file yet, and when it will be.
    flush_at: Option<f64>,
    now: f64,
    date: f64,
    awake: bool,
    rest: Option<Rest>,
    is_on_battery: bool,
    desktops: BTreeMap<String, Desktops>,
    process: Option<i32>,
    next_process: i32,
    report: u64,
    scene: u16,
}

/// The switches of the test, and what was done.
#[derive(Clone)]
pub struct Rules {
    pub installed: bool,
    pub version: String,
    pub registers: Result<(), LockScreenRefusal>,
    /// The extension starts when it is chosen.
    pub starts: bool,
    /// It hears that there is a new scene.
    pub hears: bool,
    /// The agent writes what it has in memory when it is ended, over whatever is there.
    pub writes_at_end: bool,
    /// The agent forgets the choice each time it reads it.
    pub refuses_the_choice: bool,
    /// It cleans up when it reads the file: Spaces of displays that are gone, and what counts for whole Spaces.
    pub tidies_up: bool,
    /// The extension never gets to the scene.
    pub is_blind: bool,
    /// macOS goes on naming the picture from before the extension.
    pub names_the_last: bool,
    pub surfaces: u8,
    pub problem: u8,
    pub ends: usize,
    pub extension_ends: usize,
    pub posts: usize,
    pub registrations: usize,
    /// Those that didn't trust what macOS knew.
    pub fresh: usize,
    pub store_writes: usize,
}

type MeanWhile = Box<dyn FnOnce(&FakeAgent) + Send>;

pub struct FakeAgent {
    mac: Mutex<Mac>,
    rules: Mutex<Rules>,
    folder: WallpaperFolder,
    pub while_registering: Mutex<Option<MeanWhile>>,
    /// Between reading the settings and the moment they take the old ones' place.
    pub while_writing: Mutex<Option<MeanWhile>>,
}

type Ring = (u64, f64, Rc<dyn Fn()>);

thread_local! {
    static ALARM: RefCell<Option<Ring>> = const { RefCell::new(None) };
    static EAR: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
    static WOKE: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
    static COUNT: Cell<u64> = const { Cell::new(0) };
}

/// Whatever is due by now.
pub fn rings(now: f64) {
    let due = ALARM.with(|alarm| alarm.borrow_mut().take_if(|(_, at, _)| *at <= now));
    if let Some((_, _, ring)) = due {
        ring();
    }
}

fn says_it_woke() {
    let woke = WOKE.with(|woke| woke.borrow().clone());
    if let Some(woke) = woke {
        woke();
    }
}

struct Ringing(u64);

impl Drop for Ringing {
    fn drop(&mut self) {
        let _ = ALARM.try_with(|alarm| alarm.borrow_mut().take_if(|(id, ..)| *id == self.0));
    }
}

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().expect("nobody panicked")
}

impl FakeAgent {
    pub fn new(folder: WallpaperFolder, root: Dict, desktops: BTreeMap<String, Desktops>, date: f64) -> Arc<Self> {
        let mac = Mac {
            file: store_bytes(&root, NSPropertyListFormat::BinaryFormat_v1_0),
            memory: root,
            writes: 1,
            flush_at: None,
            now: 1000.0,
            date,
            awake: true,
            rest: None,
            is_on_battery: false,
            desktops,
            process: None,
            next_process: 100,
            report: 0,
            scene: 0,
        };
        let rules = Rules {
            installed: true,
            version: "0.3.0".into(),
            registers: Ok(()),
            starts: true,
            hears: true,
            writes_at_end: false,
            refuses_the_choice: false,
            tidies_up: false,
            is_blind: false,
            names_the_last: false,
            surfaces: 1,
            problem: 0,
            ends: 0,
            extension_ends: 0,
            posts: 0,
            registrations: 0,
            fresh: 0,
            store_writes: 0,
        };
        Arc::new(Self {
            mac: Mutex::new(mac),
            rules: Mutex::new(rules),
            folder,
            while_registering: Mutex::default(),
            while_writing: Mutex::default(),
        })
    }

    pub fn rules(&self) -> Rules {
        lock(&self.rules).clone()
    }

    pub fn change<T>(&self, change: impl FnOnce(&mut Rules) -> T) -> T {
        change(&mut lock(&self.rules))
    }

    pub fn store(&self) -> Store {
        Store::read(&lock(&self.mac).file).expect("a store")
    }

    pub fn puts_store(&self, bytes: Vec<u8>) {
        let mut mac = lock(&self.mac);
        if let Some(Value::Dict(root)) = plist::parse(&bytes) {
            mac.memory = root;
        }
        (mac.file, mac.writes, mac.flush_at) = (bytes, mac.writes + 1, None);
    }

    pub fn sleeps(&self, is_asleep: bool) {
        let was_awake = std::mem::replace(&mut lock(&self.mac).awake, !is_asleep);
        if !is_asleep && !was_awake {
            says_it_woke();
        }
    }

    /// The lid is closed for a while: everything stops at once, and nobody is told before.
    pub fn naps(&self, seconds: f64) {
        lock(&self.mac).date += seconds;
        says_it_woke();
    }

    pub fn rests(&self, rest: Option<Rest>) {
        lock(&self.mac).rest = rest;
    }

    pub fn unplugs(&self, is_on_battery: bool) {
        lock(&self.mac).is_on_battery = is_on_battery;
    }

    pub fn has_process(&self) -> bool {
        lock(&self.mac).process.is_some()
    }

    pub fn dies(&self) {
        lock(&self.mac).process = None;
    }

    /// macOS starts the extension by itself.
    pub fn comes_back(&self) {
        self.starts_or_stops();
    }

    pub fn is_front(&self, display: &str, space: String) {
        lock(&self.mac).desktops.entry(display.into()).or_default().front = Some(space);
    }

    /// macOS doesn't say which Space is in front.
    pub fn has_no_front(&self, display: &str) {
        lock(&self.mac).desktops.entry(display.into()).or_default().front = None;
    }

    /// Only the record that counts for a display's Spaces without their own.
    pub fn gives_all(&self, display: &str, provider: &str) {
        let mut mac = lock(&self.mac);
        let record = individual(provider, mac.date);
        if let Some(Value::Dict(displays)) = mac.memory.get_mut("Displays") {
            displays.insert(display.into(), record);
        }
        mac.flush_at = Some(mac.now + 0.1);
    }

    pub fn adds_space(&self, display: &str, space: String) {
        lock(&self.mac).desktops.entry(display.into()).or_default().all.push(space);
    }

    /// Sets the desktop of one Space the way the agent does it: at once in memory, a moment later in the file.
    pub fn gives(&self, display: &str, space: &str, provider: &str) {
        self.records(display, space, &individual(provider, self.date()));
    }

    pub fn gives_picture(&self, display: &str, space: &str, file: &Path) {
        self.records(display, space, &picture_of(file, self.date()));
    }

    fn records(&self, display: &str, space: &str, record: &Value) {
        let mut mac = lock(&self.mac);
        let inside = |dict: &mut Dict, key: &str| -> *mut Dict {
            match dict.entry(key.to_owned()).or_insert_with(|| Value::Dict(Dict::new())) {
                Value::Dict(inside) => inside,
                _ => panic!("a dictionary"),
            }
        };
        // SAFETY: each pointer goes into the dictionary the one before came from, and nothing else touches them meanwhile.
        unsafe {
            let spaces = inside(&mut mac.memory, "Spaces");
            let of_space = inside(&mut *inside(&mut *spaces, space), "Displays");
            (*of_space).insert(display.into(), record.clone());
        }
        let front = mac.desktops.get(display).and_then(|desktops| desktops.front.clone());
        if front.as_deref() == Some(space) {
            // SAFETY: as above.
            unsafe { (*inside(&mut mac.memory, "Displays")).insert(display.into(), record.clone()) };
        }
        mac.flush_at = Some(mac.now + 0.1);
        drop(mac);
        self.starts_or_stops();
    }

    fn flush(mac: &mut Mac) {
        if mac.flush_at.take().is_some() {
            Self::flush_all(mac);
        }
    }

    fn flush_all(mac: &mut Mac) {
        mac.file = store_bytes(&mac.memory, NSPropertyListFormat::BinaryFormat_v1_0);
        mac.writes += 1;
    }

    pub fn passes(&self, seconds: f64) {
        let mut mac = lock(&self.mac);
        mac.now += seconds;
        mac.date += seconds;
        if mac.flush_at.is_some_and(|at| at <= mac.now) {
            Self::flush(&mut mac);
        }
    }

    /// What the agent shows on a Space.
    pub fn provider(&self, display: &str, space: &str) -> String {
        let bytes = store_bytes(&lock(&self.mac).memory, NSPropertyListFormat::BinaryFormat_v1_0);
        Store::read(&bytes).and_then(|store| store.chosen(Some(space), display)).map(|chosen| chosen.provider).unwrap_or_default()
    }

    pub fn is_up(&self, display: &str) -> bool {
        let front = lock(&self.mac).desktops.get(display).and_then(|desktops| desktops.front.clone()).unwrap_or_default();
        self.provider(display, &front) == PROVIDER
    }

    pub fn is_up_everywhere(&self, display: &str) -> bool {
        let spaces = lock(&self.mac).desktops.get(display).map(|desktops| desktops.all.clone()).unwrap_or_default();
        spaces.iter().all(|space| self.provider(display, space) == PROVIDER)
    }

    pub fn is_up_nowhere(&self) -> bool {
        let desktops = lock(&self.mac).desktops.clone();
        desktops.iter().all(|(display, desktops)| desktops.all.iter().all(|space| self.provider(display, space) != PROVIDER))
    }

    fn starts_or_stops(&self) {
        let is_wanted = !self.is_up_nowhere();
        let Rules { starts, surfaces, problem, .. } = self.rules();
        let mut mac = lock(&self.mac);
        if !is_wanted || !starts {
            mac.process = None;
            return;
        }
        if mac.process.is_none() {
            mac.next_process += 1;
            mac.process = Some(mac.next_process);
            drop(mac);
            self.reads_scene(surfaces, problem);
        }
    }

    /// The extension takes the scene that is there and says so.
    pub fn reads_scene(&self, surfaces: u8, problem: u8) {
        let revision = Scene::load(&self.folder).filter(|_| !self.rules().is_blind).map_or(0, |scene| scene.revision);
        let mut mac = lock(&self.mac);
        mac.scene = revision;
        mac.report = u64::from(revision) | u64::from(surfaces) << 16 | u64::from(problem) << 32 | 1 << 40;
    }

    pub fn plays(&self, playing: u8) {
        lock(&self.mac).report |= u64::from(playing) << 24;
        let heard = EAR.with(|ear| ear.borrow().clone());
        heard.expect("somebody listens")();
    }
}

impl Agent for FakeAgent {
    fn is_installed(&self) -> bool {
        self.rules().installed
    }

    fn version(&self) -> String {
        self.rules().version.clone()
    }

    fn register(&self, afresh: bool) -> Result<(), LockScreenRefusal> {
        let meanwhile = lock(&self.while_registering).take();
        if let Some(meanwhile) = meanwhile {
            meanwhile(self);
        }
        self.change(|rules| {
            rules.registrations += 1;
            rules.fresh += usize::from(afresh);
            rules.registers.clone()
        })
    }

    fn store_mark(&self) -> Option<Mark> {
        let mac = lock(&self.mac);
        (!mac.file.is_empty()).then_some((mac.writes, 0, 0))
    }

    fn read_store(&self) -> io::Result<Vec<u8>> {
        let mac = lock(&self.mac);
        if mac.file.is_empty() { Err(io::ErrorKind::NotFound.into()) } else { Ok(mac.file.clone()) }
    }

    fn write_store(&self, before: &[u8], bytes: &[u8]) -> io::Result<bool> {
        let meanwhile = lock(&self.while_writing).take();
        if let Some(meanwhile) = meanwhile {
            meanwhile(self);
        }
        let mut mac = lock(&self.mac);
        if mac.file != before {
            return Ok(false);
        }
        (mac.file, mac.writes) = (bytes.to_vec(), mac.writes + 1);
        drop(mac);
        self.change(|rules| rules.store_writes += 1);
        Ok(true)
    }

    fn end(&self, extension_too: bool) {
        let rules = self.change(|rules| {
            rules.ends += 1;
            rules.extension_ends += usize::from(extension_too);
            rules.clone()
        });
        let mut mac = lock(&self.mac);
        if rules.writes_at_end {
            Self::flush(&mut mac);
        }
        mac.flush_at = None;
        if !rules.refuses_the_choice
            && let Some(Value::Dict(root)) = plist::parse(&mac.file)
        {
            mac.memory = root;
        }
        if rules.tidies_up
            && let Some(Value::Dict(spaces)) = mac.memory.get_mut("Spaces")
        {
            spaces.remove("old");
            for space in spaces.values_mut() {
                if let Value::Dict(space) = space {
                    space.remove("Default");
                }
            }
            Self::flush_all(&mut mac);
        }
        if rules.refuses_the_choice {
            mac.flush_at = Some(mac.now);
        }
        mac.process = None;
        drop(mac);
        self.starts_or_stops();
    }

    fn pause(&self, _: Duration) {
        Self::flush(&mut lock(&self.mac));
    }

    fn process(&self) -> Option<i32> {
        lock(&self.mac).process
    }

    fn report(&self) -> u64 {
        lock(&self.mac).report
    }

    fn post(&self) {
        let (hears, surfaces, problem) = self.change(|rules| {
            rules.posts += 1;
            (rules.hears, rules.surfaces, rules.problem)
        });
        if hears && self.has_process() {
            self.reads_scene(surfaces, problem);
        }
    }

    fn is_awake(&self) -> bool {
        lock(&self.mac).awake
    }

    fn rest(&self) -> Option<Rest> {
        lock(&self.mac).rest
    }

    fn is_on_battery(&self) -> bool {
        lock(&self.mac).is_on_battery
    }

    fn desktops(&self, display: &str) -> Desktops {
        lock(&self.mac).desktops.get(display).cloned().unwrap_or_default()
    }

    fn now(&self) -> f64 {
        lock(&self.mac).now
    }

    fn date(&self) -> f64 {
        lock(&self.mac).date
    }

    fn alarm(&self, wait: f64, ring: Rc<dyn Fn()>) -> Box<dyn Any> {
        let id = COUNT.replace(COUNT.get() + 1);
        let at = self.now() + wait;
        ALARM.with(|alarm| *alarm.borrow_mut() = Some((id, at, ring)));
        Box::new(Ringing(id))
    }

    fn watch(&self, heard: Rc<dyn Fn()>, woke: Rc<dyn Fn()>) -> Box<dyn Any> {
        EAR.with(|ear| *ear.borrow_mut() = Some(heard));
        WOKE.with(|it| *it.borrow_mut() = Some(woke));
        Box::new(())
    }
}

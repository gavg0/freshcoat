//! macOS plays them as sounds of the interface: at their volume, on their speaker, and not at all where they are switched off.
//! It mixes them in with everything else and lets go of the speaker by itself, so this program never holds one.

use std::{
    cell::Cell,
    collections::HashMap,
    ffi::c_void,
    fs, io,
    path::{Path, PathBuf},
    process, ptr,
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use objc2_foundation::{NSNumber, NSString, NSURL, NSUserDefaults, ns_string};

use super::recipe::Piece;

/// What waited longer to be played would be heard after what it belongs to.
const LATE: Duration = Duration::from_millis(20);
/// After twenty minutes without a sound macOS takes 40 ms longer for the first one, after five it doesn't.
const ASLEEP: Duration = Duration::from_secs(240);
const LAST: Duration = Duration::from_millis(500);

/// Lives as long as sounds are on. Everything that asks macOS happens on a thread of its own, so nobody waits for it.
pub(super) struct Player {
    tell: mpsc::Sender<(Piece, Instant)>,
    last: Cell<Option<Instant>>,
}

impl Player {
    pub fn new(folder: PathBuf, greets: bool) -> Self {
        let (tell, asked) = mpsc::channel();
        let work = move || match Band::gather(&folder) {
            Ok(mut band) => {
                if greets {
                    band.hear(Piece::HELLO, Instant::now());
                }
                asked.into_iter().for_each(|(piece, asked)| band.hear(piece, asked));
                // The last click still has to be over.
                thread::sleep(LAST);
            }
            Err(error) => eprintln!("the sounds can't be made: {error}"),
        };
        if let Err(error) = thread::Builder::new().name("sounds".into()).spawn(work) {
            eprintln!("no thread for the sounds: {error}");
        }
        Self::telling(tell, greets.then(Instant::now))
    }

    pub(super) fn telling(tell: mpsc::Sender<(Piece, Instant)>, last: Option<Instant>) -> Self {
        Self { tell, last: Cell::new(last) }
    }

    /// The first one after a long pause would come late. It only wakes the speaker.
    pub fn play(&self, piece: Piece, now: Instant) {
        let piece = if self.sleeps(now) { Piece::Nothing } else { piece };
        self.last.set(Some(now));
        self.tell.send((piece, now)).ok();
    }

    /// Somebody is about to press something.
    pub fn wake(&self, now: Instant) {
        if self.sleeps(now) {
            self.play(Piece::Nothing, now);
        }
    }

    fn sleeps(&self, now: Instant) -> bool {
        self.last.get().is_none_or(|last| now.saturating_duration_since(last) > ASLEEP)
    }
}

/// The whole file or none of it: somebody else may be reading it just now.
fn place(file: &Path, wave: &[u8]) -> io::Result<()> {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let beside = file.with_extension(format!("{}-{}.tmp", process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
    fs::write(&beside, wave).and_then(|()| fs::rename(&beside, file)).inspect_err(|_| _ = fs::remove_file(&beside))
}

struct Band {
    known: HashMap<Piece, u32>,
    /// The speaker of the last sound, and whether it is on AirPlay.
    is_air_play: (Option<u32>, bool),
}

impl Band {
    fn gather(folder: &Path) -> io::Result<Self> {
        fs::create_dir_all(folder)?;
        let mut band = Self { known: HashMap::new(), is_air_play: (None, false) };
        for piece in Piece::all() {
            let path = folder.join(piece.name()).with_extension("wav");
            let wave = piece.wave();
            if fs::read(&path).ok().as_ref() != Some(&wave) {
                place(&path, &wave)?;
            }
            let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
            let mut id = 0;
            // SAFETY: an NSURL is a CFURL, and both pointers live as long as the call.
            let error = unsafe { AudioServicesCreateSystemSoundID(ptr::from_ref(&*url).cast(), &raw mut id) };
            if error != 0 {
                return Err(io::Error::other(format!("macOS doesn't take {}: {error}", piece.name())));
            }
            band.known.insert(piece, id);
        }
        Ok(band)
    }

    fn hear(&mut self, piece: Piece, asked: Instant) {
        if asked.elapsed() < LATE && !self.is_air_play() {
            self.play(piece);
        }
    }

    fn play(&self, piece: Piece) {
        if let Some(id) = self.known.get(&piece) {
            // SAFETY: macOS gave us this id, and nobody has to be told when it is over.
            unsafe { AudioServicesPlaySystemSoundWithCompletion(*id, ptr::null()) };
        }
    }

    fn is_air_play(&mut self) -> bool {
        let speaker = speaker();
        if self.is_air_play.0 != speaker {
            self.is_air_play = (speaker, is_air_play(speaker));
        }
        self.is_air_play.1
    }
}

impl Drop for Band {
    fn drop(&mut self) {
        for id in self.known.values() {
            // SAFETY: macOS gave us this id, and it is used nowhere else.
            unsafe { AudioServicesDisposeSystemSoundID(*id) };
        }
    }
}

/// Why nothing would be heard although sounds are on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Silence {
    /// The sounds of the interface are switched off in the settings of this Mac.
    Mac,
    /// AirPlay holds everything back for up to two seconds, so a click would come long after the press.
    AirPlay,
}

pub fn silence() -> Option<Silence> {
    let key = ns_string!("com.apple.sound.uiaudio.enabled");
    let is_on = NSUserDefaults::standardUserDefaults().objectForKey(key).and_then(|on| on.downcast::<NSNumber>().ok());
    if is_on.is_some_and(|on| !on.boolValue()) {
        return Some(Silence::Mac);
    }
    is_air_play(speaker()).then_some(Silence::AirPlay)
}

/// Where the sounds of the interface go.
fn speaker() -> Option<u32> {
    ask(SYSTEM, *b"sOut", *b"glob").filter(|speaker| *speaker != 0)
}

fn is_air_play(speaker: Option<u32>) -> bool {
    speaker.and_then(|speaker| ask(speaker, *b"tran", *b"glob")).map(u32::to_be_bytes) == Some(*b"airp")
}

const SYSTEM: u32 = 1;

#[repr(C)]
struct Address {
    what: u32,
    side: u32,
    element: u32,
}

/// The first value of a property of an audio device.
fn ask<T: Copy + Default>(of: u32, what: [u8; 4], side: [u8; 4]) -> Option<T> {
    let address = Address { what: u32::from_be_bytes(what), side: u32::from_be_bytes(side), element: 0 };
    let (mut value, mut size) = (T::default(), size_of::<T>() as u32);
    // SAFETY: macOS writes at most `size` bytes into `value`, and only plain numbers are asked for.
    let error = unsafe { AudioObjectGetPropertyData(of, &address, 0, ptr::null(), &raw mut size, (&raw mut value).cast()) };
    (error == 0 && size as usize == size_of::<T>()).then_some(value)
}

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioServicesCreateSystemSoundID(file: *const c_void, id: *mut u32) -> i32;
    fn AudioServicesDisposeSystemSoundID(id: u32) -> i32;
    fn AudioServicesPlaySystemSoundWithCompletion(id: u32, done: *const c_void);
}

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectGetPropertyData(
        of: u32,
        address: *const Address,
        extra: u32,
        extra_data: *const c_void,
        size: *mut u32,
        value: *mut c_void,
    ) -> i32;
}

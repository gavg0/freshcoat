//! The app's end of the socket. It lies in the library's folder, only its owner can open it, and it is there only while agents
//! are let in.

use std::{
    collections::HashMap,
    fs::{self, DirBuilder, Permissions},
    io::{self, ErrorKind},
    net::Shutdown,
    os::{
        fd::AsRawFd,
        unix::{
            fs::{DirBuilderExt, FileTypeExt, MetadataExt, PermissionsExt},
            net::{UnixListener, UnixStream},
        },
    },
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::Duration,
};

use async_channel::Sender;
use serde_json::Value;

use crate::wire::{Answer, Answered, Asked, Line, Lines, MOST_ASKED, PATIENCE, Who, send};

/// So many agents at a time.
const MOST: usize = 8;
/// Who doesn't read its answers for this long has gone.
const READS: Duration = Duration::from_secs(10);
/// So many calls of one agent wait for their turn while one is being done.
const WAITING: usize = 16;
/// So often one says who it is.
const NAMES: usize = 16;
/// How often a silent line is looked at.
const LOOKS: Duration = Duration::from_millis(500);

/// The path of a socket has room for 103 letters, so the shorter way there is taken.
pub fn folder(library: &Path) -> PathBuf {
    let straight = library.canonicalize().ok().filter(|straight| straight.as_os_str().len() < library.as_os_str().len());
    straight.as_deref().unwrap_or(library).join("agent")
}

pub fn socket(library: &Path) -> PathBuf {
    folder(library).join("agent.sock")
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether the same user is on the other end.
pub fn is_same_user(stream: &UnixStream) -> bool {
    let (mut user, mut group) = (0, 0);
    // SAFETY: the socket is open, and both are written before they are read.
    let asked = unsafe { libc::getpeereid(stream.as_raw_fd(), &raw mut user, &raw mut group) };
    // SAFETY: it only answers.
    asked == 0 && user == unsafe { libc::geteuid() }
}

/// The calls without an answer, and whether they were taken back.
type Owed = Arc<Mutex<HashMap<u64, bool>>>;

/// Somebody who came in.
#[derive(Clone)]
pub struct Guest {
    pub id: u64,
    stream: Arc<Mutex<UnixStream>>,
    owed: Owed,
    answers: Sender<Answered>,
}

impl Guest {
    fn new(stream: UnixStream) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        // Every answer in it is owed, so it is never full.
        let (answers, next) = async_channel::bounded::<Answered>(WAITING + 1);
        let own = Self { id: NEXT.fetch_add(1, Ordering::Relaxed), stream: Arc::new(Mutex::new(stream)), owed: Owed::default(), answers };
        let (stream, owed) = (own.stream.clone(), own.owed.clone());
        thread::Builder::new().name("agent answers".into()).spawn(move || {
            while let Ok(what) = next.recv_blocking() {
                if let Answered::Done { id, .. } = &what {
                    lock(&owed).remove(id);
                }
                if !say(&stream, &what) {
                    return;
                }
            }
        })?;
        Ok(own)
    }

    /// Blocks while they don't read: only for the thread that listens to them, which hears nothing more until then.
    fn tell(&self, what: &Answered) {
        say(&self.stream, what);
    }

    /// The answer goes out as soon as they read.
    pub fn answer(&self, id: u64, answer: Answer) {
        self.answers.try_send(Answered::Done { id, answer }).ok();
    }

    /// What they took back is never answered.
    pub fn forget(&self, id: u64) {
        lock(&self.owed).remove(&id);
    }
}

/// Lets them go when they don't read.
fn say(stream: &Mutex<UnixStream>, what: &Answered) -> bool {
    let mut stream = lock(stream);
    let is_said = send(&mut *stream, what).is_ok();
    if !is_said {
        stream.shutdown(Shutdown::Both).ok();
    }
    is_said
}

pub enum News {
    /// Also when they have another name now.
    Came(Guest, Who),
    Call {
        guest: u64,
        id: u64,
        tool: String,
        arguments: Value,
    },
    Cancel {
        guest: u64,
        id: u64,
    },
    Left(u64),
}

/// Open until it is dropped.
pub struct Door {
    file: PathBuf,
    is_shut: Arc<AtomicBool>,
    inside: Arc<Mutex<HashMap<u64, UnixStream>>>,
}

impl Door {
    /// Only for the one Freshcoat that has this library: a socket that lies there already is what a crash left.
    pub fn open(library: &Path, tell: Sender<News>) -> io::Result<Self> {
        let folder = folder(library);
        let made = DirBuilder::new().mode(0o700).create(&folder);
        made.or_else(|error| if error.kind() == ErrorKind::AlreadyExists { Ok(()) } else { Err(error) })?;
        let there = fs::symlink_metadata(&folder)?;
        // SAFETY: it only answers.
        if !there.is_dir() || there.uid() != unsafe { libc::geteuid() } {
            return Err(io::Error::other("the folder \u{201c}agent\u{201d} in the library belongs to something else"));
        }
        fs::set_permissions(&folder, Permissions::from_mode(0o700))?;
        let file = socket(library);
        match fs::symlink_metadata(&file) {
            Ok(old) if old.file_type().is_socket() => fs::remove_file(&file)?,
            Ok(_) => return Err(io::Error::other("something else is in the place of the socket")),
            Err(_) => {}
        }
        let too_long = |error: io::Error| match error.kind() {
            ErrorKind::InvalidInput => io::Error::other("the path of the library is too long"),
            _ => error,
        };
        let listener = UnixListener::bind(&file).map_err(too_long)?;
        fs::set_permissions(&file, Permissions::from_mode(0o600))?;
        let door = Self { file, is_shut: Arc::default(), inside: Arc::default() };
        let (is_shut, inside) = (door.is_shut.clone(), door.inside.clone());
        thread::Builder::new().name("agents".into()).spawn(move || {
            for stream in listener.incoming() {
                if is_shut.load(Ordering::Acquire) {
                    return;
                }
                match stream {
                    Ok(stream) if is_same_user(&stream) => let_in(stream, &inside, &tell),
                    Ok(_) => {}
                    // Too many open files: the next moment is better.
                    Err(_) => thread::sleep(Duration::from_millis(200)),
                }
            }
        })?;
        Ok(door)
    }

    /// Somebody tidied the folder up.
    pub fn is_gone(&self) -> bool {
        !self.file.exists()
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.is_shut.store(true, Ordering::Release);
        // Wakes the thread that waits for the next one.
        UnixStream::connect(&self.file).ok();
        fs::remove_file(&self.file).ok();
        if let Some(folder) = self.file.parent() {
            // Only when nothing else is in it.
            fs::remove_dir(folder).ok();
        }
        for (_, stream) in lock(&self.inside).drain() {
            stream.shutdown(Shutdown::Both).ok();
        }
    }
}

fn let_in(stream: UnixStream, inside: &Arc<Mutex<HashMap<u64, UnixStream>>>, tell: &Sender<News>) {
    let prepared = stream.set_write_timeout(Some(READS)).and_then(|()| stream.set_read_timeout(Some(LOOKS)));
    let (Ok(()), Ok(reads), Ok(ends)) = (prepared, stream.try_clone(), stream.try_clone()) else { return };
    let Ok(guest) = Guest::new(stream) else { return };
    {
        let mut inside = lock(inside);
        if inside.len() >= MOST {
            drop(inside);
            return guest.tell(&Answered::Refused { why: format!("{MOST} agents are using Freshcoat already. Try again later.") });
        }
        inside.insert(guest.id, ends);
    }
    let (inside, tell) = (inside.clone(), tell.clone());
    let id = guest.id;
    let there = inside.clone();
    let started = thread::Builder::new().name("agent".into()).spawn(move || {
        listen(&guest, reads, &tell);
        if let Some(stream) = lock(&inside).remove(&guest.id) {
            stream.shutdown(Shutdown::Both).ok();
        }
        tell.send_blocking(News::Left(guest.id)).ok();
    });
    if started.is_err() {
        lock(&there).remove(&id);
    }
}

/// Until they leave, or say something that no Freshcoat says. Whoever asks for more than is done for them waits here, and the
/// window never hears of it.
fn listen(guest: &Guest, reads: UnixStream, tell: &Sender<News>) {
    let mut lines = Lines::new(reads, MOST_ASKED).expecting();
    let mut names = 0;
    while let Ok(line) = lines.next(Some(PATIENCE)) {
        let news = match line {
            Line::Whole(line) => match serde_json::from_str(&line) {
                Ok(Asked::Hello { who }) => {
                    guest.tell(&Answered::Welcome);
                    names += 1;
                    if names > NAMES {
                        return;
                    }
                    // It says who it is itself, so its name is looked at here once more.
                    News::Came(guest.clone(), Who::named(&who.name))
                }
                Ok(Asked::Call { id, tool, arguments }) if names > 0 => {
                    let mut owed = lock(&guest.owed);
                    if owed.contains_key(&id) {
                        return;
                    }
                    if owed.len() > WAITING {
                        drop(owed);
                        let answer = Answer::problem("Too much at once. Wait for the answers that are still to come.");
                        guest.tell(&Answered::Done { id, answer });
                        continue;
                    }
                    owed.insert(id, false);
                    News::Call { guest: guest.id, id, tool, arguments }
                }
                Ok(Asked::Cancel { id }) if names > 0 => {
                    let is_news = lock(&guest.owed).get_mut(&id).is_some_and(|gone| !std::mem::replace(gone, true));
                    if !is_news {
                        continue;
                    }
                    News::Cancel { guest: guest.id, id }
                }
                Ok(_) | Err(_) => return,
            },
            Line::TooLong => {
                return guest.tell(&Answered::Refused { why: "That was too long. Send fewer pictures at once.".into() });
            }
            Line::NotText | Line::End | Line::Stuck => return,
        };
        if tell.send_blocking(news).is_err() {
            return;
        }
    }
}

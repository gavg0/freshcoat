//! Made-up apps and releases, in a folder of their own.

mod proof;
mod shelf;
mod stand_by;

use std::{
    fs,
    io::{Cursor, Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    pin::pin,
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    task::{Context, Poll, Wake, Waker},
    thread,
};

use minisign::{KeyAlgorithm, KeyPair};

use crate::{
    own::{Local, ThisCopy},
    release::Version,
    signature::Signer,
    source::Source,
};

const ID: &str = "org.example.try";
const OLD: Version = Version(0, 5, 0);
const NEW: Version = Version(0, 5, 1);

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = format!("freshcoat-update-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(&folder).unwrap();
        Self(folder.canonicalize().unwrap())
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// This copy, put there as `Freshcoat.app`, which gets its new versions from `latest`.
    fn copy(&self, key: &'static str) -> ThisCopy {
        let app = App::default().version(OLD).make(&self.at("Applications"));
        let source = Source { latest: "", files: "http://127.0.0.1:", key, certificate: None, is_rehearsal: true };
        ThisCopy { version: OLD, local: None, id: ID.into(), signer: signer(ID), app, source }
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// As a certificate would do it, for apps that have none.
fn signer(id: &str) -> Signer {
    Signer::from_line(&format!("identifier \"{id}\""))
}

/// An app that says one line when it is asked how it is.
struct App {
    id: &'static str,
    version: Version,
    needs_macos: &'static str,
    says: String,
    fails: bool,
    /// The name of a local build.
    local: Option<&'static str>,
}

impl Default for App {
    fn default() -> Self {
        Self { id: ID, version: NEW, needs_macos: "26.0", says: format!("Freshcoat {NEW}"), fails: false, local: None }
    }
}

impl App {
    fn version(self, version: Version) -> Self {
        Self { version, says: format!("Freshcoat {version}"), ..self }
    }

    fn make(&self, folder: &Path) -> PathBuf {
        let app = folder.join("Freshcoat.app");
        fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
        fs::create_dir_all(app.join("Contents/Resources")).unwrap();
        fs::write(app.join("Contents/Resources/words.txt"), "sealed").unwrap();
        let line = |key: &str, value: &str| format!("<key>{key}</key><string>{value}</string>");
        let local = self.local.map(built).map(|local| line("FreshcoatLocal", &local.name) + &line("FreshcoatBuilt", &local.built));
        let info = [
            local.unwrap_or_default(),
            line("CFBundleIdentifier", self.id),
            line("CFBundleShortVersionString", &self.version.to_string()),
            line("CFBundleVersion", &self.version.build().to_string()),
            line("CFBundleExecutable", "Freshcoat"),
            line("CFBundlePackageType", "APPL"),
            line("LSMinimumSystemVersion", self.needs_macos),
        ];
        fs::write(app.join("Contents/Info.plist"), format!("<plist version=\"1.0\"><dict>{}</dict></plist>", info.concat())).unwrap();
        let source = folder.join("app.c");
        fs::write(&source, format!("#include <stdio.h>\nint main() {{ puts(\"{}\"); return {}; }}", self.says, i32::from(self.fails)))
            .unwrap();
        run(Command::new("/usr/bin/cc").arg("-o").arg(app.join("Contents/MacOS/Freshcoat")).arg(&source));
        fs::remove_file(source).unwrap();
        seal(&app);
        app
    }
}

/// A build with that name. Its last letter says when it was made.
fn built(name: &str) -> Local {
    let minute = name.bytes().last().unwrap() % 60;
    Local { name: name.into(), built: format!("2026-12-29T18:{minute:02}:00Z") }
}

fn run(command: &mut Command) {
    let done = command.output().unwrap();
    assert!(done.status.success(), "{command:?}: {}", String::from_utf8_lossy(&done.stderr));
}

fn seal(app: &Path) {
    run(Command::new("/usr/bin/codesign").args(["--force", "--sign", "-"]).arg(app));
}

fn zip(what: &Path, to: &Path) {
    run(Command::new("/usr/bin/ditto").args(["-c", "-k", "--keepParent"]).args([what, to]));
}

/// A key that lives as long as its test.
struct Key(KeyPair);

impl Key {
    fn new() -> Self {
        Self(KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap())
    }

    fn public(&self) -> &'static str {
        self.0.pk.to_base64().leak()
    }

    fn sign(&self, file: &Path) -> String {
        minisign::sign(None, &self.0.sk, Cursor::new(fs::read(file).unwrap()), None, None).unwrap().into_string()
    }
}

/// Answers each path with a status, the length it promises, and what it really sends. Gone with the test.
fn server(answers: Vec<(&'static str, u16, usize, Vec<u8>)>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let (mut stream, mut request) = (stream.unwrap(), vec![0; 4096]);
            let count = stream.read(&mut request).unwrap_or(0);
            let request = String::from_utf8_lossy(&request[..count]).into_owned();
            let path = request.split(' ').nth(1).unwrap_or_default();
            let Some((_, status, length, body)) = answers.iter().find(|(name, ..)| *name == path) else { continue };
            write!(stream, "HTTP/1.1 {status} So\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n").ok();
            stream.write_all(body).ok();
        }
    });
    address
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

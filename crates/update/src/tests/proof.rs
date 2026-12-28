use std::cell::RefCell;

use super::*;
use crate::{
    NoAnswer,
    proof::{Failure, Step, prepare, prove},
    release::Release,
};

/// Packs what lies in `new/`, signs it and proves it, with one thing changed on the way.
fn try_out(app: &App, change: impl Fn(&Folder, &Path)) -> Result<Version, Failure> {
    let (folder, key) = (Folder::new(), Key::new());
    let copy = folder.copy(key.public());
    change(&folder, &app.make(&folder.at("new")));
    let (file, signature) = (folder.at("new.zip"), folder.at("new.zip.minisig"));
    if !file.exists() {
        zip(&folder.at("new/Freshcoat.app"), &file);
    }
    fs::write(&signature, key.sign(&file)).unwrap();
    proven(&copy, &file, &signature, &folder)
}

fn proven(copy: &ThisCopy, file: &Path, signature: &Path, folder: &Folder) -> Result<Version, Failure> {
    let to = folder.at("unpacked");
    fs::create_dir_all(&to).unwrap();
    prove(copy, NEW, file, signature, &to).map(|app| {
        assert_eq!(app, to.join("Freshcoat.app"));
        NEW
    })
}

#[test]
fn a_good_one() {
    assert_eq!(try_out(&App::default(), |_, _| {}), Ok(NEW));
}

#[test]
fn only_what_we_signed() {
    let (folder, key, stranger) = (Folder::new(), Key::new(), Key::new());
    let copy = folder.copy(key.public());
    let app = App::default().make(&folder.at("new"));
    let (file, signature) = (folder.at("new.zip"), folder.at("new.zip.minisig"));
    zip(&app, &file);
    let good = key.sign(&file);
    let check = |sign: &str| {
        fs::write(&signature, sign).unwrap();
        proven(&copy, &file, &signature, &folder)
    };
    assert_eq!(check(&stranger.sign(&file)), Err(Failure::NotOurs), "somebody else's key");
    assert_eq!(check(""), Err(Failure::NotOurs), "no signature");
    assert_eq!(check("<html>Not found</html>"), Err(Failure::NotOurs));
    let other = folder.at("other");
    fs::write(&other, "something else we signed").unwrap();
    assert_eq!(check(&key.sign(&other)), Err(Failure::NotOurs), "the signature of another file");
    assert!(!folder.at("unpacked/Freshcoat.app").exists(), "nobody looked into any of them");

    let mut bytes = fs::read(&file).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 1;
    fs::write(&file, &bytes).unwrap();
    assert_eq!(check(&good), Err(Failure::NotOurs), "one bit is different");
    bytes[middle] ^= 1;
    fs::write(&file, &bytes).unwrap();
    assert_eq!(check(&good), Ok(NEW));
}

#[test]
fn only_newer_ones() {
    for version in [OLD, Version(0, 4, 9), Version(0, 5, 2)] {
        assert_eq!(try_out(&App::default().version(version), |_, _| {}), Err(Failure::NotNewer), "{version} said it was {NEW}");
    }
}

#[test]
fn only_the_same_app() {
    let stranger = App { id: "org.example.other", ..App::default() };
    assert_eq!(try_out(&stranger, |_, _| {}), Err(Failure::NotTheSame), "another id");
    let changed = |_: &Folder, app: &Path| fs::write(app.join("Contents/Resources/words.txt"), "changed").unwrap();
    assert_eq!(try_out(&App::default(), changed), Err(Failure::NotTheSame), "changed after it was sealed");
    let two = |folder: &Folder, app: &Path| {
        run(Command::new("/bin/cp").arg("-R").args([app, &folder.at("new/Another.app")]));
        run(Command::new("/usr/bin/ditto").args(["-c", "-k"]).args([folder.at("new"), folder.at("new.zip")]));
    };
    assert_eq!(try_out(&App::default(), two), Err(Failure::NotTheSame), "two apps");
    let link = |folder: &Folder, app: &Path| {
        fs::create_dir(folder.at("link")).unwrap();
        std::os::unix::fs::symlink(app, folder.at("link/Freshcoat.app")).unwrap();
        run(Command::new("/usr/bin/ditto").args(["-c", "-k"]).args([folder.at("link"), folder.at("new.zip")]));
    };
    assert_eq!(try_out(&App::default(), link), Err(Failure::NotTheSame), "only a way to an app");
}

/// Without a certificate the line names one build, so no other one is ever the same.
#[test]
fn the_signer_decides() {
    let folder = Folder::new();
    let one = App::default().make(&folder.at("one"));
    let other = App::default().version(OLD).make(&folder.at("other"));
    let signer = Signer::of(&one).unwrap();
    assert!(!signer.is_by(None));
    assert_eq!(signer.check(&one), Ok(()));
    assert!(signer.check(&other).is_err());
    let sealed = Signer::from_line("identifier \"a\" and certificate leaf = H\"00ab\"");
    assert!(sealed.is_by(None) && sealed.is_by(Some("00ab")) && !sealed.is_by(Some("00")) && !sealed.is_by(Some("ab00")));
    assert!(Signer::from_line("nonsense (").check(&one).is_err());
    assert!(signer.check(&folder.at("nothing.app")).is_err());
}

#[test]
fn only_what_runs_here() {
    let newest = App { needs_macos: "99.1", ..App::default() };
    assert_eq!(try_out(&newest, |_, _| {}), Err(Failure::NeedsMacOS("99.1".into())));
    let crashes = App { fails: true, ..App::default() };
    assert_eq!(try_out(&crashes, |_, _| {}), Err(Failure::DoesNotRun));
    let odd = App { says: "Hello".into(), ..App::default() };
    assert_eq!(try_out(&odd, |_, _| {}), Err(Failure::DoesNotRun));
}

/// Loads from a server on this Mac. Gives what came of it and whether anything was left lying around.
fn load(change: impl Fn(&mut Vec<(&'static str, u16, usize, Vec<u8>)>, &mut Release)) -> (Result<Version, Failure>, Vec<Step>) {
    let (folder, key) = (Folder::new(), Key::new());
    let copy = folder.copy(key.public());
    let file = folder.at("made.zip");
    zip(&App::default().make(&folder.at("new")), &file);
    let (bytes, signature) = (fs::read(&file).unwrap(), key.sign(&file).into_bytes());
    let mut release = Release { size: bytes.len() as u64, ..Release::made_up(NEW, "") };
    let mut answers = vec![("/new.zip", 200, bytes.len(), bytes), ("/new.zip.minisig", 200, signature.len(), signature)];
    change(&mut answers, &mut release);
    let address = server(answers);
    release.file = format!("{address}/new.zip");
    release.signature = format!("{address}/new.zip.minisig");
    let steps = RefCell::new(Vec::new());
    let ready = wait(prepare(copy.clone(), release, |step| steps.borrow_mut().push(step)));
    let done = ready.map(|ready| {
        assert!(ready.app.starts_with(ready.stage.unpacked()));
        let lies_at = ready.app.clone();
        drop(ready);
        assert!(!lies_at.exists(), "nothing stays of one that isn't used");
        NEW
    });
    assert_eq!(crate::own::About::of(&copy.app).unwrap().version, OLD, "the app that runs is still the one it was");
    (done, steps.into_inner())
}

#[test]
fn loads_and_proves() {
    let (done, steps) = load(|_, _| {});
    assert_eq!(done, Ok(NEW));
    assert_eq!((steps.first(), steps.last()), (Some(&Step::Loading(0.0)), Some(&Step::Checking)));
}

#[test]
fn what_can_go_wrong_on_the_way() {
    assert_eq!(load(|answers, _| answers[0].3.truncate(500)).0, Err(Failure::BrokeOff), "the connection drops in the middle");
    assert_eq!(load(|answers, _| answers[0].1 = 500).0, Err(Failure::Server(500)));
    assert_eq!(load(|answers, _| answers[1].1 = 404).0, Err(Failure::Server(404)), "the signature is gone");
    assert_eq!(load(|_, release| release.size -= 1).0, Err(Failure::NotOurs), "longer than it said");
    let (done, steps) = load(|_, release| release.size = 1 << 60);
    assert!(matches!(done, Err(Failure::NoRoom(_))), "the disk is full");
    assert_eq!(steps, [Step::Loading(0.0)], "that is known before anything is loaded");
}

#[test]
fn no_release_is_a_normal_answer() {
    let not_found = br#"{"message":"Not Found","status":"404"}"#.to_vec();
    let ask = |status, body: &[u8]| {
        let latest = format!("{}/latest", server(vec![("/latest", status, body.len(), body.to_vec())])).leak();
        wait(crate::load::ask(&Source { latest, files: "http://127.0.0.1:", key: "", certificate: None, is_rehearsal: true }))
    };
    assert_eq!(ask(404, &not_found).unwrap_err(), NoAnswer::Nothing, "the repository or its first release isn't there yet");
    assert_eq!(ask(200, b"[]").unwrap_err(), NoAnswer::Nothing);
    assert_eq!(ask(403, b"").unwrap_err(), NoAnswer::Later, "too many questions from this address");
}

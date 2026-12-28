//! What of the real Mac can be tried without changing it.

use objc2_foundation::NSProcessInfo;

use super::*;
use crate::testing::scratch;

#[test]
fn the_clock_stands_still_while_the_mac_sleeps() {
    let uptime = NSProcessInfo::processInfo().systemUptime();
    assert!((time_awake() - uptime).abs() < 5.0);
}

#[test]
fn only_a_copy_in_applications_with_the_usual_library_counts() {
    let home = Path::new("/Users/somebody");
    let library = home.join("Library/Application Support/Freshcoat");
    assert!(is_in_place(Path::new("/Applications/Freshcoat.app"), &library, home));
    assert!(is_in_place(&home.join("Applications/Freshcoat.app"), &library, home));
    assert!(!is_in_place(Path::new("/Volumes/Freshcoat/Freshcoat.app"), &library, home));
    assert!(!is_in_place(Path::new("/Applications/Freshcoat.app"), Path::new("/tmp/library"), home));
}

#[test]
fn a_file_is_replaced_with_its_permissions() {
    let folder = scratch("replace");
    let file = folder.join("Index.plist");
    assert!(replace(&file, b"", b"new").is_err());
    fs::write(&file, b"old").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    let mark = read_mark(&file);
    let left = folder.join(format!(".Index.plist.freshcoat-{}", std::process::id()));
    fs::write(&left, b"half of something longer").unwrap();
    assert!(replace(&file, b"old", b"new").unwrap());
    assert_eq!(fs::read(&file).unwrap(), b"new");
    assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    assert_ne!(read_mark(&file), mark);
    // The agent wrote its own meanwhile.
    assert!(!replace(&file, b"old", b"newer").unwrap());
    assert_eq!(fs::read(&file).unwrap(), b"new");
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
    fs::remove_dir_all(folder).ok();
}

#[test]
fn processes_are_found_by_their_program() {
    let me = std::env::current_exe().unwrap().canonicalize().unwrap();
    let found = processes(|path| Path::new(path) == me);
    assert!(found.contains(&(std::process::id() as i32)), "{found:?}");
    assert!(processes(|path| path == "/nowhere").is_empty());
}

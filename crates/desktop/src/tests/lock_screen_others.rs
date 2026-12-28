//! Another app that draws wallpapers sets its own while Freshcoat's extension is chosen: who it was, in the log and on the page.

use super::{desk::*, fake::*, *};
use crate::{engine::fake_mac::*, world::DesktopEvent};

const ON: LockScreenState = LockScreenState::On { playing: false };

fn picture_of_walls() -> PathBuf {
    std::env::home_dir().expect("a home").join("Library/Application Support/Bright Walls/now/Blue One.png")
}

fn picked(app: Option<&str>) -> LockScreenState {
    LockScreenState::Refused(LockScreenRefusal::Picked(app.map(str::to_owned)))
}

impl Desk {
    fn another_app_sets(&self, display: &str, spaces: impl IntoIterator<Item = i32>) {
        self.somebody_sets(display, spaces, &picture_of_walls());
    }

    fn somebody_sets(&self, display: &str, spaces: impl IntoIterator<Item = i32>, file: &Path) {
        for space in spaces {
            self.agent.gives_picture(display, &space_id(display, space), file);
            self.mac.puts(display, space, DesktopImage::filling(file));
        }
        self.pass(1.0);
        self.happens(DesktopEvent::Woke);
    }

    fn lines(&self, what: &str) -> Vec<String> {
        self.log().lines().filter(|line| line.contains(what)).map(str::to_owned).collect()
    }
}

#[test]
fn the_log_names_the_desktops_that_differ_and_not_the_one_in_front() {
    let desk = Desk::on_with("blue-sheets");
    desk.pass(5.0);
    desk.another_app_sets(MBP, [1, 2]);
    assert!(desk.agent.is_up(MBP), "Freshcoat is still in front");
    let lines = desk.lines("another wallpaper was set");
    assert_eq!(lines.len(), 2, "{}", desk.log());
    for (line, space) in lines.iter().zip([1, 2]) {
        assert!(line.contains(short_id(MBP, space).as_str()), "{line}");
        assert!(line.contains(IMAGE) && line.contains(&*picture_of_walls().to_string_lossy()), "{line}");
        assert!(!line.contains(PROVIDER), "{line}");
    }
    let picture = desk.picture_on(MBP);
    assert_eq!((picture.is_declined, picture.other_app.as_deref()), (true, Some("Bright Walls")));
    assert_eq!((desk.picture_on(WIDE).is_declined, desk.lock().state()), (false, ON));
}

fn short_id(display: &str, space: i32) -> String {
    format!("on Space {} (", super::hand_over::short(&space_id(display, space)))
}

#[test]
fn the_app_is_named_until_freshcoat_is_asked_back() {
    let desk = Desk::on_with("blue-sheets");
    desk.pass(5.0);
    desk.another_app_sets(MBP, 0..3);
    desk.another_app_sets(WIDE, 0..2);
    assert_eq!(desk.lock().state(), picked(Some("Bright Walls")), "{}", desk.log());
    // Freshcoat's own picture is on the desktop again by now, so only its notes still know.
    desk.pass(60.0);
    desk.restart(true);
    desk.pass(5.0);
    assert_eq!(desk.lock().state(), picked(Some("Bright Walls")), "{}", desk.log());

    desk.lock().use_again(None);
    desk.pass(10.0);
    assert_eq!((desk.lock().state(), desk.picture_on(MBP).other_app), (ON, None), "{}", desk.log());
    // The next one is yours.
    desk.pass(5.0);
    desk.somebody_sets(MBP, 0..3, Path::new("/Users/you/Pictures/Holiday.jpg"));
    let picture = desk.picture_on(MBP);
    assert_eq!((picture.is_declined, picture.other_app), (true, None), "{}", desk.log());
}

#[test]
fn a_wallpaper_you_picked_names_nobody() {
    let desk = Desk::on_with("blue-sheets");
    desk.pass(5.0);
    let kept = std::env::home_dir().expect("a home").join("Library/Containers/com.apple.wallpaper.extension.image/Data/1.heic");
    desk.somebody_sets(MBP, 0..3, &kept);
    // One of the photos in Freshcoat's own library.
    desk.somebody_sets(WIDE, 0..2, &desk.mac.folder.photos().join("1.heic"));
    assert_eq!(desk.lock().state(), picked(None), "{}", desk.log());
    assert_eq!(desk.lines("another wallpaper was set").len(), 5);
}

#[test]
fn with_a_pick_of_yours_on_the_other_display_the_app_is_still_named() {
    let desk = Desk::on_with("blue-sheets");
    desk.pass(5.0);
    desk.somebody_sets(MBP, 0..3, Path::new("/Users/you/Pictures/Holiday.jpg"));
    desk.another_app_sets(WIDE, 0..2);
    assert_eq!(desk.lock().state(), picked(Some("Bright Walls")), "{}", desk.log());
    assert_eq!([MBP, WIDE].map(|display| desk.picture_on(display).other_app), [None, Some("Bright Walls".to_owned())]);
}

#[test]
fn notes_from_before_there_were_names_can_be_read() {
    let before = br#"{"displays":{"mbp":{"at":5,"declined":true,"plain":{},"spaces":["a"]}},"version":"1"}"#;
    let folder = WallpaperFolder::new(crate::testing::scratch("notes"));
    std::fs::create_dir_all(folder.root.join("live")).unwrap();
    std::fs::write(folder.root.join("live/choice.json"), before).unwrap();
    let memo = Memo::load(&folder);
    std::fs::remove_dir_all(&folder.root).ok();
    assert!(memo.displays["mbp"].declined && memo.displays["mbp"].other_app.is_none());
}

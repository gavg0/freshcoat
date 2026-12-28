//! Folders from Finder, files of Freshcoat's own among photos, and what stays out.

use std::{cell::RefCell, fs, path::PathBuf, rc::Rc};

use freshcoat_model::Arrived;
use gpui::AsyncApp;

use crate::{desk::*, tests, videos::Bag};

tests![
    a_folder_brings_everything_in_it_once,
    a_folder_without_photos_says_so,
    the_reasons_are_one_click_away,
    a_file_of_freshcoats_own_goes_to_who_asks_about_it,
    copying_many_can_be_stopped,
];

fn arrivals(desk: &Desk) -> Rc<RefCell<Vec<Arrived>>> {
    let (all, heard) = (Rc::new(RefCell::new(Vec::new())), desk.model.clone());
    let own = all.clone();
    desk.cx.update(|cx| cx.subscribe(&heard, move |_, news: &Arrived, _| own.borrow_mut().push(news.clone())).detach());
    all
}

/// `photo` of that name, moved into a folder of the holiday.
fn put(desk: &Desk, place: &str) -> PathBuf {
    let holiday = desk.folder.root.join("Holiday");
    let to = holiday.join(place);
    fs::create_dir_all(to.parent().unwrap()).unwrap();
    fs::rename(desk.photo(to.file_name().unwrap().to_str().unwrap()), &to).unwrap();
    holiday
}

async fn a_folder_brings_everything_in_it_once(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let heard = arrivals(&desk);
    let before = desk.read(|model| model.pictures().len());
    put(&desk, "b lake.png");
    put(&desk, "day two/a hill of sand.png");
    put(&desk, "Photos.photoslibrary/inside.png");
    put(&desk, ".hidden/secret one.png");
    let holiday = put(&desk, "day two/deeper/the sea.png");
    fs::copy(holiday.join("b lake.png"), holiday.join("day two/the same lake.png")).unwrap();
    fs::write(holiday.join("list.txt"), "towels").unwrap();
    std::os::unix::fs::symlink(&holiday, holiday.join("day two/round and round")).unwrap();

    desk.go(|model, cx| model.take_in(vec![holiday.clone()], None, cx)).await;
    let names = || {
        let mut names: Vec<_> = desk.read(|model| model.pictures().values().map(|own| own.name.clone()).collect());
        names.sort();
        names
    };
    for name in ["a hill of sand", "b lake", "the sea"] {
        assert!(names().contains(&name.to_owned()), "{name}");
    }
    assert_eq!((names().len(), desk.notice().as_deref()), (before + 3, Some("Added 3 photos")));
    let came = heard.borrow().clone();
    let Some(Arrived::Pictures(ids)) = came.first() else { panic!("nobody was told: {came:?}") };
    assert_eq!(ids.len(), 3);

    // Later on nothing that is put into it follows, and once more it is all known.
    desk.go(|model, cx| model.take_in(vec![holiday], None, cx)).await;
    assert_eq!((names().len(), desk.notice().as_deref()), (before + 3, Some("Those are in the library already")));
    desk.go(|model, cx| model.undo(cx));
    assert_eq!(names().len(), before);
}

async fn a_folder_without_photos_says_so(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let folder = desk.folder.root.join("Taxes");
    fs::create_dir_all(folder.join("2026")).unwrap();
    fs::write(folder.join("2026/sum.txt"), "too much").unwrap();
    desk.go(|model, cx| model.take_in(vec![folder], None, cx)).await;
    assert_eq!(desk.notice().as_deref(), Some("There is no photo or video in Taxes."));
}

async fn the_reasons_are_one_click_away(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let (one, two) = (desk.photo("beach.png"), desk.photo("the lake.png"));
    let [words, list] = ["words.txt", "list.txt"].map(|name| {
        let file = one.with_file_name(name);
        fs::write(&file, "words").unwrap();
        file
    });
    desk.go(|model, cx| model.take_in(vec![one, words, two, list], None, cx)).await;
    let said = desk.read(|model| model.notice().cloned()).unwrap();
    assert_eq!(said.text, "Added 2 photos. 2 files stayed out");
    assert_eq!((said.action.as_deref(), said.other.as_deref()), (Some("Undo"), Some("Why?")));
    desk.go(|model, cx| model.perform_other(cx));
    assert_eq!(desk.notice().as_deref(), Some("words.txt and list.txt aren't photos or videos Freshcoat can read."));
}

async fn a_file_of_freshcoats_own_goes_to_who_asks_about_it(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let heard = arrivals(&desk);
    let photo = desk.photo("beach.png");
    let file = photo.with_file_name("Autumn.freshcoat");
    fs::write(&file, "{}").unwrap();
    let one = desk.go(|model, cx| model.take_in(vec![file.clone(), photo], None, cx)).await;
    assert_eq!(one.unwrap().name, "beach");
    assert_eq!(*heard.borrow(), [Arrived::Files(vec![file.clone()])]);
    assert!(desk.notice().is_none(), "it isn't called unreadable");
    desk.go(|model, cx| model.bring_photos(vec![file.clone()], GLASS, cx, |_, _, _| true));
    assert!(desk.go(|model, cx| model.bring_in(vec![file], cx)).await.is_empty());
    assert_eq!(heard.borrow().len(), 3);
}

async fn copying_many_can_be_stopped(cx: AsyncApp) {
    let bag = Bag::new(cx);
    let desk = &bag.desk;
    let before = desk.read(|model| model.pictures().len());
    let files: Vec<_> = (0..40).map(|index| bag.video(&format!("{index}.mov"), &format!("slow {index}"))).collect();
    let taken = desk.go(|model, cx| model.take_in(files, None, cx));
    desk.until(|model| model.notice().is_some_and(|notice| notice.text.starts_with("Copying"))).await;
    let said = desk.read(|model| model.notice().cloned()).unwrap();
    assert!(said.text.ends_with(" of 40…") && said.action.as_deref() == Some("Stop"), "{}", said.text);
    desk.go(|model, cx| model.perform_notice(cx));
    taken.await;
    let came = desk.read(|model| model.pictures().len()) - before;
    assert!(came > 0 && came < 40, "{came} came in before it was stopped");
    assert_eq!(desk.notice(), Some(format!("Added {came} videos")));
}

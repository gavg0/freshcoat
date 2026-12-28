//! What is said about photos from Finder, and what Undo then does.

use std::path::PathBuf;

use freshcoat_kit::{Picture, SunLight};
use freshcoat_model::fixtures::photo_file;
use gpui::AsyncApp;

use crate::{desk::*, tests};

tests![
    photos_that_were_in_it_are_no_news,
    a_light_that_changed_is_said_and_can_be_undone,
    one_that_isnt_a_photo_is_named_beside_the_others,
    of_several_on_one_light_one_goes_in,
    the_first_of_several_on_a_light_was_in_it,
    taking_in_names_what_isnt_a_photo,
    the_main_picture_on_the_last_light_of_its_own,
    undo_leaves_what_you_changed_since_the_drop,
    undo_puts_one_that_moved_back_in_its_place,
];

struct Bag {
    desk: Desk,
    photos: Vec<PathBuf>,
    words: PathBuf,
}

/// The text, whether it is a problem, and whether there is an Undo.
type Said = (String, bool, bool);

impl Bag {
    fn new(cx: AsyncApp) -> Self {
        let desk = Desk::new(vec![laptop()], false, cx);
        let folder = desk.folder.root.join("camera");
        std::fs::create_dir_all(&folder).unwrap();
        let photos = [HALO, EMBER, BLUE].into_iter().enumerate().map(|(index, id)| {
            let file = folder.join(format!("photo {index}.heic"));
            desk.read(|model| photo_file(model, id, &file)).unwrap();
            file
        });
        let (photos, words) = (photos.collect(), folder.join("words.txt"));
        std::fs::write(&words, "not a photo").unwrap();
        Self { desk, photos, words }
    }

    fn and_words(&self, photos: &[PathBuf]) -> Vec<PathBuf> {
        [std::slice::from_ref(&self.words), photos].concat()
    }

    fn said(&self) -> Option<Said> {
        self.desk.read(|model| model.notice().map(|own| (own.text.to_string(), own.is_problem, own.action.is_some())))
    }

    async fn bring(&self, files: &[PathBuf], to: &'static str, light: Option<SunLight>) -> Said {
        self.desk.go(|model, cx| {
            model.dismiss_notice(cx);
            model.bring_photos(files.to_vec(), to, cx, move |model, ids, cx| match light {
                Some(light) => model.swap(light, &ids[0], to, cx),
                None => ids.iter().all(|id| model.place_picture(id, to, 0, cx)),
            });
        });
        self.desk.until(|model| model.notice().is_some()).await;
        self.said().unwrap()
    }

    fn named(&self, name: &str) -> Option<Picture> {
        self.desk.read(|model| model.pictures().values().find(|picture| picture.name == name).cloned())
    }

    fn count(&self) -> usize {
        self.desk.read(|model| model.pictures().len())
    }
}

fn news(text: &str) -> Said {
    (text.into(), false, true)
}

fn no_news(text: &str) -> Said {
    (text.into(), false, false)
}

fn problem(text: &str) -> Said {
    (text.into(), true, true)
}

async fn photos_that_were_in_it_are_no_news(cx: AsyncApp) {
    let bag = Bag::new(cx);
    let (one, both) = (&bag.photos[..1], &bag.photos[..2]);
    assert_eq!(bag.bring(one, GLASS, None).await, news("Added photo 0"));
    assert_eq!(bag.bring(one, GLASS, None).await, no_news("photo 0 is already in Glass Works"));
    assert_eq!(bag.bring(both, GLASS, None).await, news("Added photo 1"));
    assert_eq!(bag.bring(both, GLASS, None).await, no_news("They are already in Glass Works"));
}

async fn a_light_that_changed_is_said_and_can_be_undone(cx: AsyncApp) {
    let bag = Bag::new(cx);
    let one = &bag.photos[..1];
    assert_eq!(bag.bring(one, HALO, Some(SunLight::Dawn)).await, news("Added photo 0"));
    let before = bag.desk.collection(HALO);
    assert_eq!(bag.bring(one, HALO, Some(SunLight::Dawn)).await, no_news("photo 0 is already in Slow Halo"));
    assert_eq!(bag.bring(one, HALO, Some(SunLight::Night)).await, news("Night shows photo 0 now"));
    assert_ne!(bag.desk.collection(HALO).sun, before.sun);
    bag.desk.undo();
    let after = bag.desk.collection(HALO);
    assert_eq!((after.sun, after.pictures), (before.sun.clone(), before.pictures.clone()));

    // The main picture on a light that has its own.
    let mut lit = before;
    lit.sun.picture = Some(bag.named("photo 0").unwrap().id);
    lit.sun.swaps = [(SunLight::Night, HALO.to_owned())].into();
    bag.desk.save(&lit);
    assert_eq!(bag.bring(one, HALO, Some(SunLight::Night)).await, news("Night shows photo 0 now"));
    assert!(bag.desk.collection(HALO).sun.swaps.is_empty());
    bag.desk.undo();
    assert_eq!(bag.desk.collection(HALO).sun, lit.sun);
}

async fn one_that_isnt_a_photo_is_named_beside_the_others(cx: AsyncApp) {
    let bag = Bag::new(cx);
    let (before, count) = (bag.desk.collection(GLASS), bag.count());
    let files = bag.and_words(&bag.photos[..2]);
    let said = problem("Added 2 photos. words.txt isn't a photo or video Freshcoat can read");
    assert_eq!(bag.bring(&files, GLASS, None).await, said);
    assert_eq!(bag.desk.collection(GLASS).pictures.len(), before.pictures.len() + 2);
    bag.desk.undo();
    assert_eq!((bag.desk.collection(GLASS).pictures, bag.count()), (before.pictures, count));
    bag.bring(&bag.photos[..2], GLASS, None).await;
    let (text, is_problem, has_undo) = bag.bring(&files, GLASS, None).await;
    assert_eq!(text, "They are already in Glass Works. words.txt isn't a photo or video Freshcoat can read");
    assert!(is_problem && !has_undo);
    let (text, is_problem, has_undo) = bag.bring(&bag.and_words(&[]), GLASS, None).await;
    assert_eq!(text, "words.txt isn't a photo or video Freshcoat can read.");
    assert!(is_problem && !has_undo);
}

async fn of_several_on_one_light_one_goes_in(cx: AsyncApp) {
    let bag = Bag::new(cx);
    let (before, count) = (bag.desk.collection(HALO), bag.count());
    assert_eq!(bag.bring(&bag.photos, HALO, Some(SunLight::Night)).await, news("Added photo 0. The other 2 are in the library"));
    assert_eq!((bag.desk.collection(HALO).pictures.len(), bag.count()), (before.pictures.len() + 1, count + 3));
    bag.desk.undo();
    let after = bag.desk.collection(HALO);
    assert_eq!((after.pictures, after.sun, bag.count()), (before.pictures, before.sun, count));
}

async fn the_first_of_several_on_a_light_was_in_it(cx: AsyncApp) {
    let bag = Bag::new(cx);
    bag.bring(&bag.photos[..1], HALO, None).await;
    let (before, count) = (bag.desk.collection(HALO), bag.count());
    let both = &bag.photos[..2];
    let said = bag.bring(both, HALO, Some(SunLight::Night)).await;
    assert_eq!(said, news("Night shows photo 0 now. The other one is in the library"));
    bag.desk.undo();
    let after = bag.desk.collection(HALO);
    assert_eq!((after.pictures, after.sun, bag.count()), (before.pictures, before.sun, count));
    assert!(bag.named("photo 0").is_some() && bag.named("photo 1").is_none());
}

async fn taking_in_names_what_isnt_a_photo(cx: AsyncApp) {
    let bag = Bag::new(cx);
    let count = bag.count();
    let take = async |photos: &[PathBuf], into: Option<&str>| {
        let one = bag.desk.go(|model, cx| model.take_in(bag.and_words(photos), into, cx)).await;
        (one.is_some(), bag.said().unwrap())
    };
    let both = &bag.photos[..2];
    assert_eq!(take(both, None).await, (false, problem("Added 2 photos. words.txt isn't a photo or video Freshcoat can read")));
    bag.desk.undo();
    assert_eq!(bag.count(), count);
    let one = &bag.photos[..1];
    assert_eq!(
        take(one, Some(GLASS)).await,
        (false, problem("Added photo 0 to Glass Works. words.txt isn't a photo or video Freshcoat can read"))
    );
    // One alone comes back to be finished.
    assert_eq!(take(one, None).await, (true, ("words.txt isn't a photo or video Freshcoat can read.".into(), true, false)));
}

/// All six are lit again then. Undo brings back every picture that went with it.
async fn the_main_picture_on_the_last_light_of_its_own(cx: AsyncApp) {
    let bag = Bag::new(cx);
    let one = &bag.photos[..1];
    bag.bring(one, HALO, None).await;
    let main = bag.named("photo 0").unwrap().id;
    let mut own = bag.desk.collection(HALO);
    own.sun.picture = Some(main.clone());
    own.sun.swaps = SunLight::ALL.map(|light| (light, main.clone())).into();
    own.sun.swaps.insert(SunLight::Night, EMBER.into());
    bag.desk.save(&own);
    assert_eq!(bag.bring(one, HALO, Some(SunLight::Night)).await, news("Night shows photo 0 now"));
    assert!(bag.desk.collection(HALO).sun.swaps.is_empty());
    bag.desk.undo();
    let after = bag.desk.collection(HALO);
    assert_eq!((after.sun, after.pictures), (own.sun, own.pictures));
}

async fn undo_leaves_what_you_changed_since_the_drop(cx: AsyncApp) {
    let bag = Bag::new(cx);
    let (before, count) = (bag.desk.collection(HALO), bag.count());
    bag.bring(&bag.photos[..1], HALO, Some(SunLight::Night)).await;
    assert!(bag.desk.go(|model, cx| model.swap(SunLight::Noon, BLUE, HALO, cx)));
    bag.desk.undo();
    let after = bag.desk.collection(HALO);
    let mut wanted = before.clone();
    wanted.sun.swaps.insert(SunLight::Noon, BLUE.into());
    assert_eq!((after.sun, bag.count()), (wanted.sun, count));
    assert!(before.pictures.iter().all(|id| after.pictures.contains(id)) && after.pictures.contains(&BLUE.to_owned()));
}

async fn undo_puts_one_that_moved_back_in_its_place(cx: AsyncApp) {
    let bag = Bag::new(cx);
    bag.bring(&bag.photos[..1], GLASS, None).await;
    let photo = bag.named("photo 0").unwrap().id;
    assert!(bag.desk.go(|model, cx| model.place_picture(&photo, GLASS, 9, cx)));
    let before = bag.desk.collection(GLASS).pictures;
    assert_eq!(bag.bring(&bag.photos[..2], GLASS, None).await, news("Added photo 1"));
    assert_ne!(bag.desk.collection(GLASS).pictures[2..], before[1..]);
    bag.desk.undo();
    assert_eq!(bag.desk.collection(GLASS).pictures, before);
}

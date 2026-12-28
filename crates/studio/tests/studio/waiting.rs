//! Unfinished work is there again the next time, however Freshcoat ended.

use std::{fs, os::unix::fs::PermissionsExt};

use freshcoat_kit::{Picture, Recipe, WallpaperFolder, photo_base::PhotoBase};
use freshcoat_model::{Draft, Unfinished, WallpaperModel, fixtures::Fixture};
use freshcoat_studio::{
    desk,
    editor::{Hand, StudioEditor},
};
use gpui::{AppContext, AsyncApp, Entity};

use crate::editor::colors;

crate::tests! { [
    it_is_there_after_quitting_and_after_a_crash, only_what_the_hand_left_is_written, kept_or_taken_back_it_waits_no_more,
    what_cant_be_read_is_put_aside, without_its_photo_it_still_opens, it_waits_until_other_work_takes_its_place,
    changes_to_a_library_picture_wait_too, without_room_it_says_so,
] [] }

fn at(folder: Option<&WallpaperFolder>, cx: &AsyncApp) -> Entity<WallpaperModel> {
    cx.update(|cx| {
        desk::clear(cx);
        let own = Fixture { showing: None, place: None, has_mac_wallpapers: false, folder: folder.cloned(), ..Fixture::default() };
        own.model(cx)
    })
}

fn ember(model: &Entity<WallpaperModel>, cx: &AsyncApp) -> Picture {
    cx.read_entity(model, |model, _| model.picture("starter-ember-pour").expect("a starter").clone())
}

fn open(model: &Entity<WallpaperModel>, draft: Option<Draft>, cx: &AsyncApp) -> Entity<StudioEditor> {
    cx.update(|cx| {
        model.update(cx, |model, _| model.draft = draft);
        desk::open(model, cx).editor
    })
}

fn blue(editor: &Entity<StudioEditor>, cx: &AsyncApp) {
    cx.update(|cx| editor.act(cx, |editor| editor.change(|recipe| recipe.colors = colors("cobalt"))));
}

/// A write is on a thread of its own.
async fn on_disk(folder: &WallpaperFolder, is_it: impl Fn(Option<Unfinished>) -> bool, cx: &AsyncApp) -> bool {
    for _ in 0..100 {
        if is_it(folder.read(&folder.draft())) {
            return true;
        }
        cx.background_executor().timer(std::time::Duration::from_millis(10)).await;
    }
    false
}

async fn it_is_there_after_quitting_and_after_a_crash(mut cx: AsyncApp) {
    for quits in [true, false] {
        let first = at(None, &cx);
        let folder = cx.read_entity(&first, |model, _| model.folder.clone());
        let mine = open(&first, Some(Draft::new(ember(&first, &cx).recipe, "Mine")), &cx);
        assert!(!folder.draft().exists());
        blue(&mine, &cx);
        let draft = cx.read_entity(&mine, |own, _| own.draft());
        if quits {
            cx.update_entity(&first, |model, _| model.quit());
        }
        assert!(on_disk(&folder, |work| work.is_some_and(|work| work.draft == draft), &cx).await);

        let next = at(Some(&folder), &cx);
        assert_eq!(cx.read_entity(&next, |model, _| model.unfinished().map(|work| work.draft.clone())), Some(draft.clone()));
        let again = open(&next, None, &cx);
        assert!(again != mine);
        cx.read_entity(&again, |own, _| assert!(own.draft() == draft && own.has_unsaved_work()));
        // It is as much work as before: leaving says so and it goes on waiting.
        cx.update(|cx| desk::leave(&again, &next, false, cx));
        cx.read_entity(&next, |model, _| assert!(model.notice().is_some_and(|own| own.text.ends_with("It waits in the Studio."))));
        assert!(on_disk(&folder, |work| work.is_some_and(|work| work.draft == draft), &cx).await);
    }
}

async fn only_what_the_hand_left_is_written(cx: AsyncApp) {
    let model = at(None, &cx);
    let folder = cx.read_entity(&model, |model, _| model.folder.clone());
    let mine = open(&model, Some(Draft::new(ember(&model, &cx).recipe, "Mine")), &cx);
    for step in 1..=20 {
        cx.update(|cx| mine.act(cx, |editor| editor.drag("grain", |recipe| recipe.grain = step as f32 / 40.0)));
        assert!(cx.read_entity(&model, |model, _| model.unfinished().is_none()));
    }
    assert!(on_disk(&folder, |work| work.is_some_and(|work| work.draft.recipe.grain == 0.5), &cx).await);
}

async fn kept_or_taken_back_it_waits_no_more(cx: AsyncApp) {
    for is_kept in [true, false] {
        let model = at(None, &cx);
        let folder = cx.read_entity(&model, |model, _| model.folder.clone());
        let mine = open(&model, Some(Draft::new(ember(&model, &cx).recipe, "Mine")), &cx);
        blue(&mine, &cx);
        assert!(on_disk(&folder, |work| work.is_some(), &cx).await);
        cx.update(|cx| match is_kept {
            true => model.update(cx, |model, cx| desk::keep(&mine, model, cx)),
            false => mine.act(cx, StudioEditor::undo),
        });
        assert!(on_disk(&folder, |work| work.is_none(), &cx).await && !folder.draft().exists());
        assert!(cx.read_entity(&model, |model, _| model.unfinished().is_none()));
    }
}

async fn what_cant_be_read_is_put_aside(cx: AsyncApp) {
    let folder = cx.read_entity(&at(None, &cx), |model, _| model.folder.clone());
    for text in ["", "{", r#"{"draft":{"name":"From tomorrow","recipe":{"base":{"kind":"wormhole"}}}}"#] {
        fs::write(folder.draft(), text).unwrap();
        let model = at(Some(&folder), &cx);
        cx.read_entity(&model, |model, _| assert!(model.is_loaded() && model.unfinished().is_none() && model.notice().is_none()));
        assert_eq!(fs::read_to_string(folder.root.join("draft-unreadable.json")).unwrap(), text);
        assert!(!folder.draft().exists());
        open(&model, None, &cx);
    }
    // Not even something that isn't a file is in the way.
    fs::create_dir(folder.draft()).unwrap();
    assert!(cx.read_entity(&at(Some(&folder), &cx), |model, _| model.is_loaded() && model.unfinished().is_none()));
}

async fn without_its_photo_it_still_opens(cx: AsyncApp) {
    let model = at(None, &cx);
    let folder = cx.read_entity(&model, |model, _| model.folder.clone());
    let source = folder.store_photo(b"a photo", "png").unwrap();
    let recipe = Recipe::plain(PhotoBase::new(source)).with_grain(0.2);
    let work = Unfinished { draft: Draft::new(recipe.clone(), "Lone Tree 2"), photo_name: Some("Lone Tree".into()) };
    folder.write(&work, &folder.draft()).unwrap();
    // While it waits its photo isn't one nobody uses.
    let late = freshcoat_kit::adding(freshcoat_kit::now(), 40.0 * 86_400.0);
    folder.sweep_photos(late, 0.0, &[]);
    assert_eq!(fs::read_dir(folder.photos()).unwrap().count(), 1);

    fs::remove_dir_all(folder.photos()).unwrap();
    let next = at(Some(&folder), &cx);
    let again = open(&next, None, &cx);
    cx.read_entity(&again, |own, _| assert!(own.recipe() == &recipe && own.has_unsaved_work()));
}

async fn it_waits_until_other_work_takes_its_place(mut cx: AsyncApp) {
    let model = at(None, &cx);
    let folder = cx.read_entity(&model, |model, _| model.folder.clone());
    let recipe = ember(&model, &cx).recipe;
    let mine = open(&model, Some(Draft::new(recipe.clone(), "Mine")), &cx);
    blue(&mine, &cx);
    cx.update(|cx| desk::leave(&mine, &model, false, cx));
    let draft = cx.read_entity(&mine, |own, _| own.draft());

    // Only looked at.
    let other = open(&model, Some(Draft::new(recipe.clone().with_seed(7.0), "Other")), &cx);
    cx.update(|cx| desk::leave(&other, &model, false, cx));
    assert!(on_disk(&folder, |work| work.is_some_and(|work| work.draft == draft), &cx).await);
    assert!(open(&model, None, &cx) == mine);

    let other = open(&model, Some(Draft::new(recipe.with_seed(7.0), "Other")), &cx);
    cx.update_entity(&model, |model, cx| model.dismiss_notice(cx));
    blue(&other, &cx);
    cx.update_entity(&model, |model, cx| {
        let notice = model.notice().expect("an offer");
        assert_eq!(notice.text.as_ref(), "Mine isn't in the library yet. The Studio holds only one.");
        model.perform_notice(cx);
        assert!(model.pictures().values().any(|picture| picture.name == "Mine" && picture.recipe == draft.recipe));
    });
    assert!(on_disk(&folder, |work| work.is_some_and(|work| work.draft.name == "Other"), &cx).await);
}

async fn changes_to_a_library_picture_wait_too(mut cx: AsyncApp) {
    let model = at(None, &cx);
    let folder = cx.read_entity(&model, |model, _| model.folder.clone());
    let ember = ember(&model, &cx);
    let draft = || Draft { picture: Some(ember.id.clone()), ..Draft::new(ember.recipe.clone(), ember.name.clone()) };
    blue(&open(&model, Some(draft()), &cx), &cx);
    assert!(on_disk(&folder, |work| work.is_some(), &cx).await);

    // The same picture, opened from the Library: as you left it.
    let next = at(Some(&folder), &cx);
    let again = open(&next, Some(draft()), &cx);
    cx.read_entity(&again, |own, _| assert!(own.recipe().colors == colors("cobalt") && own.saved().is_some()));
    cx.read_entity(&next, |model, _| assert_eq!(model.notice().unwrap().text.as_ref(), "Ember Pour, as you left it"));
    cx.update_entity(&next, |model, cx| desk::keep(&again, model, cx));
    let kept = cx.read_entity(&next, |model, _| model.picture(&ember.id).cloned().unwrap());
    assert_eq!(kept.recipe.colors, colors("cobalt"));

    // Deleted meanwhile, it is new work.
    folder.write(&Unfinished { draft: draft(), photo_name: None }, &folder.draft()).unwrap();
    folder.save_picture(&Picture { deleted_at: Some(freshcoat_kit::now()), ..kept }).unwrap();
    let last = at(Some(&folder), &cx);
    let again = open(&last, None, &cx);
    cx.read_entity(&again, |own, _| assert!(own.saved().is_none() && own.has_unsaved_work()));
}

async fn without_room_it_says_so(mut cx: AsyncApp) {
    let model = at(None, &cx);
    let folder = cx.read_entity(&model, |model, _| model.folder.clone());
    let mine = open(&model, Some(Draft::new(ember(&model, &cx).recipe, "Mine")), &cx);
    fs::set_permissions(&folder.root, fs::Permissions::from_mode(0o555)).unwrap();
    blue(&mine, &cx);
    cx.update(|cx| desk::leave(&mine, &model, false, cx));
    fs::set_permissions(&folder.root, fs::Permissions::from_mode(0o755)).unwrap();
    cx.read_entity(&model, |model, _| {
        let said = "Mine isn't in the library yet. It can't be saved, so it is gone when you quit.";
        assert_eq!(model.notice().expect("a notice").text.as_ref(), said);
    });
    // With room again quitting saves it.
    cx.update_entity(&model, |model, _| model.quit());
    assert!(folder.draft().exists());
}

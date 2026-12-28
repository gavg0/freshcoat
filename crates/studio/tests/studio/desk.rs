//! What you made in the Studio when you go back and open something else.

use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

use freshcoat_kit::{Picture, Recipe};
use freshcoat_model::{Draft, Navigator, WallpaperModel, fixtures::Fixture};
use freshcoat_studio::{
    StudioPage, desk,
    editor::{Hand, StudioEditor},
    hsb::HSB,
};
use gpui::{App, AppContext, AsyncApp, Entity, Keystroke, WindowOptions};

use crate::editor::colors;

crate::tests! { [
    another_picture_offers_to_keep_your_work, changes_to_a_library_picture_are_kept_in_it, opening_the_same_again_goes_on_with_it,
    another_version_of_it_opens_as_it_is_now, a_library_picture_is_the_same_work_from_every_page,
    a_picked_colour_is_the_same_after_reading_it_back, a_new_name_from_elsewhere_stays, nothing_is_said_when_nothing_is_lost,
    leaving_keeps_the_work_and_says_so,
    tab_takes_what_was_typed_as_enter_does,
    a_collection_that_couldnt_take_it_isnt_said_to_have_it, work_that_couldnt_be_kept_stays,
] [] }

/// Until it is dropped, nothing can be written there.
struct Full(PathBuf);

impl Full {
    fn new(folder: PathBuf) -> Self {
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
        Self(folder)
    }
}

impl Drop for Full {
    fn drop(&mut self) {
        fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755)).ok();
    }
}

struct Desk {
    model: Entity<WallpaperModel>,
    ember: Picture,
}

fn desk(cx: &mut App) -> Desk {
    let model = Fixture { showing: None, place: None, has_mac_wallpapers: false, ..Fixture::default() }.model(cx);
    let ember = model.read(cx).picture("starter-ember-pour").expect("a starter").clone();
    model.update(cx, |model, cx| model.dismiss_notice(cx));
    desk::clear(cx);
    Desk { model, ember }
}

impl Desk {
    fn open(&self, recipe: &Recipe, name: &str, picture: Option<&str>, cx: &mut App) -> Entity<StudioEditor> {
        let draft = Draft { picture: picture.map(str::to_owned), ..Draft::new(recipe.clone(), name) };
        self.model.update(cx, |model, _| model.draft = Some(draft));
        desk::open(&self.model, cx).editor
    }

    fn open_ember(&self, cx: &mut App) -> Entity<StudioEditor> {
        self.open(&self.ember.recipe, &self.ember.name, Some(&self.ember.id), cx)
    }

    /// What the page does when you go back, without its notice.
    fn go_back(&self, editor: &Entity<StudioEditor>, cx: &mut App) {
        editor.act(cx, StudioEditor::rest);
        let own = editor.read(cx);
        let draft = own.has_unsaved_work().then(|| own.draft());
        self.model.update(cx, |model, _| model.draft = draft);
    }

    fn keep(&self, editor: &Entity<StudioEditor>, cx: &mut App) {
        self.model.update(cx, |model, cx| desk::keep(editor, model, cx));
    }

    fn notice(&self, cx: &App) -> (String, String) {
        let notice = self.model.read(cx).notice();
        notice.map_or_else(Default::default, |own| (own.text.to_string(), own.action.as_ref().map(ToString::to_string).unwrap_or_default()))
    }

    fn perform(&self, cx: &mut App) {
        self.model.update(cx, |model, cx| model.perform_notice(cx));
    }
}

fn set_grain(editor: &Entity<StudioEditor>, cx: &mut App) {
    editor.act(cx, |editor| editor.change(|recipe| recipe.grain = 0.4));
}

async fn another_picture_offers_to_keep_your_work(cx: AsyncApp) {
    cx.update(|cx| {
        let desk = desk(cx);
        let mine = desk.open(&desk.ember.recipe, "Ember Pour", None, cx);
        mine.act(cx, |editor| editor.change(|recipe| recipe.colors = colors("cobalt")));
        mine.act(cx, |editor| editor.rename("My hour of work"));
        desk.go_back(&mine, cx);
        let other = desk.open(&desk.ember.recipe, "Sky Arch", None, cx);
        assert!(other != mine && other.read(cx).name() == "Sky Arch" && desk::work(cx).is_some_and(|work| work.editor == other));
        assert_eq!(desk.notice(cx), ("My hour of work isn't in the library yet.".into(), "Keep it".into()));
        desk.perform(cx);
        let kept = desk.model.read(cx).pictures().values().find(|picture| picture.name == "My hour of work").cloned();
        assert_eq!(kept.map(|picture| picture.recipe).as_ref(), Some(mine.read(cx).recipe()));
        // Only the old one was kept, and the new one is still what the Studio works on.
        let (other, mine) = (other.read(cx), mine.read(cx));
        assert!(desk.model.read(cx).draft == Some(other.draft()) && other.saved().is_none() && !mine.has_unsaved_work());
    });
}

async fn changes_to_a_library_picture_are_kept_in_it(cx: AsyncApp) {
    cx.update(|cx| {
        let desk = desk(cx);
        let mine = desk.open_ember(cx);
        set_grain(&mine, cx);
        desk.go_back(&mine, cx);
        let count = desk.model.read(cx).pictures().len();
        assert!(desk.open(&desk.ember.recipe, "Sky Arch", None, cx) != mine);
        assert_eq!(desk.notice(cx).0, "What you changed on Ember Pour isn't in the library yet.");
        desk.perform(cx);
        let model = desk.model.read(cx);
        assert!(model.picture(&desk.ember.id).is_some_and(|picture| picture.recipe.grain == 0.4) && model.pictures().len() == count);
    });
}

async fn opening_the_same_again_goes_on_with_it(cx: AsyncApp) {
    cx.update(|cx| {
        for is_kept in [false, true] {
            let desk = desk(cx);
            let id = is_kept.then_some(desk.ember.id.as_str());
            let open = |cx: &mut App| desk.open(&desk.ember.recipe, &desk.ember.name, id, cx);
            let mine = open(cx);
            set_grain(&mine, cx);
            desk.go_back(&mine, cx);
            assert!(open(cx) == mine);
            let own = mine.read(cx);
            assert!(own.recipe().grain == 0.4 && own.can_undo() && desk.model.read(cx).draft == Some(own.draft()));
            assert_eq!(desk.notice(cx), ("Ember Pour, as you left it".into(), String::new()));
        }
    });
}

/// Another program may have changed the picture meanwhile.
async fn another_version_of_it_opens_as_it_is_now(cx: AsyncApp) {
    cx.update(|cx| {
        let desk = desk(cx);
        let mine = desk.open_ember(cx);
        set_grain(&mine, cx);
        desk.go_back(&mine, cx);
        let mut changed = desk.ember.clone();
        changed.recipe.colors = colors("cobalt");
        desk.model.update(cx, |model, cx| model.save_picture(&changed, cx));
        let now = desk.open(&changed.recipe, &changed.name, Some(&changed.id), cx);
        let count = desk.model.read(cx).pictures().len();
        assert!(now != mine && now.read(cx).recipe().colors == colors("cobalt"));
        // In the same picture it would overwrite what the Studio shows now.
        assert_eq!(desk.notice(cx).1, "Keep a copy");
        desk.perform(cx);
        let model = desk.model.read(cx);
        assert!(model.picture(&changed.id).is_some_and(|picture| picture.recipe == changed.recipe) && model.pictures().len() == count + 1);
        assert!(!now.read(cx).is_unsaved());
        assert!(model.pictures().values().any(|picture| picture.id != changed.id && picture.recipe == *mine.read(cx).recipe()));
    });
}

async fn a_library_picture_is_the_same_work_from_every_page(cx: AsyncApp) {
    cx.update(|cx| {
        let desk = desk(cx);
        let draft = Draft {
            picture: Some(desk.ember.id.clone()),
            collection: Some("starter-glass-works".into()),
            ..Draft::new(desk.ember.recipe.clone(), desk.ember.name.clone())
        };
        desk.model.update(cx, |model, _| model.draft = Some(draft));
        let mine = desk::open(&desk.model, cx).editor;
        set_grain(&mine, cx);
        desk.go_back(&mine, cx);
        assert!(desk.open_ember(cx) == mine && mine.read(cx).recipe().grain == 0.4);
    });
}

/// The folder watcher reads every saved picture again.
async fn a_picked_colour_is_the_same_after_reading_it_back(cx: AsyncApp) {
    cx.update(|cx| {
        let desk = desk(cx);
        let picked = HSB { hue: 0.123, saturation: 0.7, brightness: 0.6 }.rgb();
        assert_eq!(freshcoat_kit::RGB::from_hex(&picked.hex()), Some(picked));
        let mine = desk.open_ember(cx);
        mine.act(cx, |editor| editor.change(|recipe| recipe.colors[0] = picked));
        desk.keep(&mine, cx);
        set_grain(&mine, cx);
        desk.go_back(&mine, cx);
        let kept = desk.model.read(cx).picture(&desk.ember.id).expect("kept").recipe.clone();
        let read: Recipe = serde_json::from_str(&serde_json::to_string(&kept).expect("written")).expect("read");
        assert!(desk.open(&read, &desk.ember.name, Some(&desk.ember.id), cx) == mine && mine.read(cx).recipe().grain == 0.4);
    });
}

async fn a_new_name_from_elsewhere_stays(cx: AsyncApp) {
    cx.update(|cx| {
        let desk = desk(cx);
        let mine = desk.open_ember(cx);
        let renamed = Picture { name: "Night Pour".into(), ..desk.ember.clone() };
        desk.model.update(cx, |model, cx| model.save_picture(&renamed, cx));
        set_grain(&mine, cx);
        desk.keep(&mine, cx);
        let now = |cx: &App| desk.model.read(cx).picture(&desk.ember.id).cloned().expect("kept");
        assert!(now(cx).name == "Night Pour" && now(cx).recipe.grain == 0.4);
        mine.act(cx, |editor| editor.rename("Mine"));
        desk.keep(&mine, cx);
        assert_eq!(now(cx).name, "Mine");
    });
}

async fn nothing_is_said_when_nothing_is_lost(cx: AsyncApp) {
    cx.update(|cx| {
        let desk = desk(cx);
        let looked = desk.open(&desk.ember.recipe, "Ember Pour", None, cx);
        desk.go_back(&looked, cx);
        let kept = desk.open_ember(cx);
        set_grain(&kept, cx);
        desk.keep(&kept, cx);
        desk.go_back(&kept, cx);
        desk.open(&desk.ember.recipe, "Sky Arch", None, cx);
        assert_eq!(desk.notice(cx), Default::default());
    });
}

async fn leaving_keeps_the_work_and_says_so(cx: AsyncApp) {
    cx.update(|cx| {
        let desk = desk(cx);
        let mine = desk.open(&desk.ember.recipe, "Ember Pour", None, cx);
        desk::leave(&mine, &desk.model, true, cx);
        assert!(desk.model.read(cx).draft.is_some() && desk.notice(cx) == Default::default());
        desk::leave(&mine, &desk.model, false, cx);
        assert!(desk.model.read(cx).draft.is_none());

        set_grain(&mine, cx);
        desk::leave(&mine, &desk.model, false, cx);
        assert!(desk.model.read(cx).draft == Some(mine.read(cx).draft()));
        let said = "Ember Pour isn't in the library yet. It waits in the Studio.";
        assert_eq!(desk.notice(cx), (said.into(), "Keep it".into()));
        // Back in the Studio nothing waits any more.
        assert!(desk::open(&desk.model, cx).editor == mine);
        assert_eq!(desk.notice(cx), Default::default());

        desk::leave(&mine, &desk.model, false, cx);
        desk.perform(cx);
        assert!(desk.model.read(cx).draft.is_none() && !mine.read(cx).has_unsaved_work());
    });
}

async fn a_collection_that_couldnt_take_it_isnt_said_to_have_it(cx: AsyncApp) {
    cx.update(|cx| {
        for is_copy in [false, true] {
            let desk = desk(cx);
            let draft =
                Draft { collection: Some("starter-glass-works".into()), ..Draft::new(desk.ember.recipe.clone().with_seed(99.0), "Mine") };
            desk.model.update(cx, |model, _| model.draft = Some(draft));
            let mine = desk::open(&desk.model, cx).editor;
            let _full = Full::new(desk.model.read(cx).folder.collections());
            desk.model.update(cx, |model, cx| if is_copy { desk::keep_copy(&mine, model, cx) } else { desk::keep(&mine, model, cx) });
            let model = desk.model.read(cx);
            assert!(model.notice().is_some_and(|own| own.is_problem && own.text.contains("couldn't be saved")), "{:?}", desk.notice(cx));
            assert!(model.pictures().values().any(|picture| picture.name == "Mine"));
        }
    });
}

async fn work_that_couldnt_be_kept_stays(cx: AsyncApp) {
    cx.update(|cx| {
        let desk = desk(cx);
        let mine = desk.open(&desk.ember.recipe, "Mine", None, cx);
        set_grain(&mine, cx);
        desk::leave(&mine, &desk.model, false, cx);
        let _full = Full::new(desk.model.read(cx).folder.pictures());
        desk.perform(cx);
        let model = desk.model.read(cx);
        assert!(model.notice().is_some_and(|own| own.is_problem && own.text.contains("couldn't be saved")), "{:?}", desk.notice(cx));
        assert!(model.draft == Some(mine.read(cx).draft()) && mine.read(cx).has_unsaved_work());
    });
}

async fn tab_takes_what_was_typed_as_enter_does(cx: AsyncApp) {
    let made = cx.update(|cx| {
        freshcoat_ui::init(cx);
        let model = desk(cx).model;
        cx.open_window(WindowOptions { show: false, focus: false, ..Default::default() }, |window, cx| {
            let navigator = cx.new(Navigator::new);
            cx.new(|cx| StudioPage::new(model, navigator, window, cx))
        })
    });
    let window = made.await.expect("a window");
    cx.update(|cx| {
        let bound = |key: &str, field: &str| {
            let all = cx.all_bindings_for_input(&[Keystroke::parse(String::leak(key.to_owned())).expect("a key")]);
            let of_field = |binding: &gpui::KeyBinding| binding.predicate().is_some_and(|context| context.to_string().ends_with(field));
            all.into_iter().find(of_field).map(|binding| binding.action().name())
        };
        assert!(bound("tab", "FreshcoatField").is_some() && bound("tab", "FreshcoatField") == bound("enter", "FreshcoatField"));
        assert_eq!(bound("tab", "FreshcoatLines"), bound("cmd-enter", "FreshcoatLines"));
    });
    window.update(&mut cx.clone(), |_, window, _| window.remove_window()).expect("still open");
}

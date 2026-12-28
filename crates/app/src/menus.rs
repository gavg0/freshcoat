//! The menu bar at the top of the screen, and the keys of what is in it.

use bezel::ui::input as field;
use gpui::{App, KeyBinding, Menu, MenuItem, OsAction, SharedString};

use crate::{actions::*, root::Offers};

pub fn install(cx: &mut App) {
    cx.bind_keys(keys());
    show(&Offers::default(), cx);
    cx.set_dock_menu(vec![MenuItem::action("Skip to the next picture", Skip), MenuItem::action("Settings…", ToggleSettings)]);
}

/// Whether an entry can be chosen is up to who answers its action: `Root` only answers what makes sense at the moment.
pub(crate) fn show(offers: &Offers, cx: &App) {
    cx.set_menus(menus(offers));
}

fn keys() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("cmd-,", ToggleSettings, None),
        KeyBinding::new("cmd-h", HideFreshcoat, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("alt-cmd-q", QuitCompletely, None),
        KeyBinding::new("cmd-n", NewByStyle, None),
        KeyBinding::new("cmd-o", Import, None),
        KeyBinding::new("shift-cmd-e", ExportAll, None),
        KeyBinding::new("cmd-w", CloseWindow, None),
        KeyBinding::new("cmd-[", Back, None),
        KeyBinding::new("cmd-r", CheckAgain, None),
        KeyBinding::new("ctrl-cmd-f", FullScreen, None),
        KeyBinding::new("cmd-m", Minimize, None),
        KeyBinding::new("cmd-1", GoHome, None),
        KeyBinding::new("cmd-2", GoLibrary, None),
        KeyBinding::new("cmd-3", GoShuffle, None),
        KeyBinding::new("cmd-4", GoStudio, None),
        KeyBinding::new("cmd-5", GoPictures, None),
        KeyBinding::new("cmd-6", GoScreens, None),
        KeyBinding::new("cmd-7", GoPhotos, None),
    ]
}

/// "Undo Delete IMG 4413"
fn named(word: &str, what: Option<&SharedString>) -> SharedString {
    what.filter(|what| !what.is_empty()).map_or_else(|| word.to_owned().into(), |what| format!("{word} {what}").into())
}

fn menus(offers: &Offers) -> [Menu; 7] {
    let line = MenuItem::separator;
    let updates =
        offers.newer.as_ref().map_or("Check for Updates…".into(), |version| SharedString::from(format!("Freshcoat {version} Is Here…")));
    [
        Menu::new("Freshcoat").items([
            MenuItem::action("About Freshcoat", About),
            MenuItem::action(updates, LookForUpdates),
            line(),
            MenuItem::action("Settings…", ToggleSettings),
            line(),
            MenuItem::action("Hide Freshcoat", HideFreshcoat),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            line(),
            MenuItem::action("Quit and Keep Wallpapers Running", Quit),
            MenuItem::action("Quit Completely", QuitCompletely),
        ]),
        Menu::new("File").items([
            MenuItem::action("New Collection by Style…", NewByStyle),
            MenuItem::action("New Empty Collection", NewEmpty),
            line(),
            MenuItem::action("Add Photos or Files…", Import),
            MenuItem::action("Export Everything…", ExportAll),
            line(),
            MenuItem::action("Close Window", CloseWindow),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action(named("Undo", offers.undo.as_ref()), field::Undo, OsAction::Undo),
            MenuItem::os_action(named("Redo", offers.redo.as_ref()), field::Redo, OsAction::Redo),
            line(),
            MenuItem::os_action("Cut", field::Cut, OsAction::Cut),
            MenuItem::os_action("Copy", field::Copy, OsAction::Copy),
            MenuItem::os_action("Paste", field::Paste, OsAction::Paste),
            MenuItem::os_action("Select All", field::SelectAll, OsAction::SelectAll),
        ]),
        Menu::new("View").items([
            MenuItem::action("Check Again", CheckAgain),
            MenuItem::action("Skip to the Next Picture", SkipOnce),
            line(),
            MenuItem::action(if offers.is_full_screen { "Exit Full Screen" } else { "Enter Full Screen" }, FullScreen),
        ]),
        Menu::new("Go").items([
            MenuItem::action("Home", GoHome),
            MenuItem::action("Library", GoLibrary),
            MenuItem::action("Shuffle", GoShuffle),
            MenuItem::action("Photos", GoPhotos),
            MenuItem::action("Studio", GoStudio),
            MenuItem::action("Your Pictures", GoPictures),
            MenuItem::action("Screens", GoScreens),
            line(),
            MenuItem::action("Back", Back),
        ]),
        Menu::new("Window").items([
            MenuItem::action("Minimize", Minimize),
            MenuItem::action("Zoom", Zoom),
            line(),
            MenuItem::action("Freshcoat", ShowWindow),
        ]),
        Menu::new("Help").items([MenuItem::action("Show the Introduction", Introduce)]),
    ]
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn full_screen_has_a_way_back() {
        let title = |is_full_screen| {
            let titles = menus(&Offers { is_full_screen, ..Offers::default() }).into_iter().flat_map(|menu| menu.items).filter_map(
                |item| match item {
                    MenuItem::Action { name, .. } if name.ends_with("Full Screen") => Some(name.to_string()),
                    _ => None,
                },
            );
            titles.collect::<Vec<_>>()
        };
        assert_eq!((title(false), title(true)), (vec!["Enter Full Screen".to_owned()], vec!["Exit Full Screen".to_owned()]));
    }

    #[test]
    fn a_newer_version_is_named() {
        let second = |newer: Option<SharedString>| match menus(&Offers { newer, ..Offers::default() })[0].items.get(1) {
            Some(MenuItem::Action { name, .. }) => name.to_string(),
            _ => String::new(),
        };
        assert_eq!((second(None), second(Some("0.5.1".into()))), ("Check for Updates…".into(), "Freshcoat 0.5.1 Is Here…".into()));
    }

    #[test]
    fn what_goes_back_is_named() {
        let first = |undo: Option<&'static str>| match menus(&Offers { undo: undo.map(Into::into), ..Offers::default() })[2].items.first() {
            Some(MenuItem::Action { name, .. }) => name.to_string(),
            _ => String::new(),
        };
        assert_eq!([first(None), first(Some("")), first(Some("Delete Coals"))], ["Undo", "Undo", "Undo Delete Coals"]);
    }

    #[test]
    fn no_key_does_two_things() {
        let keys: Vec<String> = keys().iter().map(|key| format!("{:?}", key.keystrokes())).collect();
        assert_eq!(keys.iter().collect::<HashSet<_>>().len(), keys.len(), "{keys:?}");
    }
}

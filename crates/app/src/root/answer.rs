//! What the menu bar and its keys do, and what it offers.

use bezel::ui::input as field;
use freshcoat_model::{Like, Route, Section};
use gpui::{Context, Div, InteractiveElement, KeyDownEvent, Keystroke, SharedString, Window, prelude::FluentBuilder};

use super::Root;
use crate::{actions::*, menus, shell};

/// What the menu bar is made for. Whether an entry can be chosen isn't in here: that is asked for when somebody looks.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct Offers {
    pub is_full_screen: bool,
    /// The version somebody could get.
    pub newer: Option<SharedString>,
    /// What goes back with ⌘Z. None while the page or a field does that by itself.
    pub undo: Option<SharedString>,
    pub redo: Option<SharedString>,
}

impl Root {
    fn offers(&self, window: &Window, cx: &Context<Self>) -> Offers {
        let model = self.model.read(cx);
        let steps = !self.has_own_steps(window, cx);
        Offers {
            is_full_screen: window.is_fullscreen(),
            newer: model.newer_version().cloned(),
            undo: steps.then(|| model.undo_title()).flatten(),
            redo: steps.then(|| model.redo_title()).flatten(),
        }
    }

    pub(super) fn follow_menu(&mut self, window: &Window, cx: &mut Context<Self>) {
        let offers = self.offers(window, cx);
        if self.menu.as_ref() != Some(&offers) {
            menus::show(&offers, cx);
            self.menu = Some(offers);
        }
    }

    /// The Studio's drawing, Shuffle's pictures and what is typed into a field have steps of their own.
    fn has_own_steps(&self, window: &Window, cx: &Context<Self>) -> bool {
        self.asking(cx).is_some()
            || self.introducing().is_some()
            || matches!(self.navigator.read(cx).current(), Route::Studio | Route::Shuffle)
            || self.is_drawn && window.context_stack().iter().any(|context| context.contains("TextField"))
    }

    /// ⌘Z that nobody had a use for.
    pub(super) fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let (key, with) = (event.keystroke.key.as_str(), event.keystroke.modifiers);
        let is_free = self.asking(cx).is_none() && self.introducing().is_none();
        if key != "z" || !with.platform || with.alt || with.control || !is_free {
            return;
        }
        cx.stop_propagation();
        self.model.update(cx, |model, cx| if with.shift { model.redo(cx) } else { model.undo(cx) });
    }

    /// The menu bar shows an entry as disabled while nobody here answers it.
    pub(super) fn answer(&self, el: Div, cx: &mut Context<Self>) -> Div {
        let el = el
            .on_action(cx.listener(|own, _: &CheckAgain, _, cx| own.model.update(cx, |model, cx| model.refresh(cx))))
            .on_action(cx.listener(|_, _: &CloseWindow, window, cx| shell::close(window, cx)))
            .on_action(|_: &Minimize, window, _| window.minimize_window())
            .on_action(|_: &Zoom, window, _| window.zoom_window())
            .on_action(|_: &FullScreen, window, _| window.toggle_fullscreen());
        if self.asking(cx).is_some() || self.introducing().is_some() {
            return el;
        }
        let model = self.model.read(cx);
        let skips = model.skipped(model.home_display().as_deref()).is_some();
        let navigator = self.navigator.read(cx);
        let goes_back = navigator.before().is_some();
        let takes_back = matches!(navigator.current(), Route::Home | Route::Studio | Route::Shuffle);
        let (undoes, redoes) = (takes_back || model.undo_title().is_some(), takes_back || model.redo_title().is_some());
        el.on_action(cx.listener(|own, _: &ToggleSettings, _, cx| own.navigator.update(cx, |navigator, cx| navigator.toggle_settings(cx))))
            .on_action(cx.listener(|own, _: &Introduce, _, cx| own.model.update(cx, |model, cx| model.introduce_again(cx))))
            .on_action(cx.listener(|own, _: &NewByStyle, _, cx| own.go(Route::Styles(Like::Nothing), cx)))
            .on_action(cx.listener(|own, _: &NewEmpty, _, cx| {
                freshcoat_library::begin_collection(cx);
                own.go(Route::Library(Section::Collections), cx);
            }))
            .on_action(cx.listener(|own, _: &GoHome, _, cx| own.go(Route::Home, cx)))
            .on_action(cx.listener(|own, _: &GoLibrary, _, cx| own.go(Route::LIBRARY, cx)))
            .on_action(cx.listener(|own, _: &GoShuffle, _, cx| own.go(Route::Shuffle, cx)))
            .on_action(cx.listener(|own, _: &GoStudio, _, cx| own.go(Route::Studio, cx)))
            .on_action(cx.listener(|own, _: &GoPictures, _, cx| own.go(Route::Library(Section::Pictures), cx)))
            .on_action(cx.listener(|own, _: &GoPhotos, _, cx| own.go(Route::Photo, cx)))
            .on_action(cx.listener(|own, _: &GoScreens, _, cx| own.go(Route::Library(Section::Screens), cx)))
            .when(goes_back, |el| {
                el.on_action(cx.listener(|own, _: &Back, _, cx| own.navigator.update(cx, |navigator, cx| navigator.back(cx))))
            })
            .when(skips, |el| el.on_action(|_: &SkipOnce, _, cx| cx.dispatch_action(&Skip)))
            // A field answers these itself. The entry does what it says; without a name the page knows what comes next.
            .when(undoes, |el| {
                el.on_action(cx.listener(|own, _: &field::Undo, window, cx| {
                    if own.menu.as_ref().is_some_and(|menu| menu.undo.is_some()) {
                        own.model.update(cx, |model, cx| _ = model.undo(cx));
                    } else {
                        strike("cmd-z", window, cx);
                    }
                }))
            })
            .when(redoes, |el| {
                el.on_action(cx.listener(|own, _: &field::Redo, window, cx| {
                    if own.menu.as_ref().is_some_and(|menu| menu.redo.is_some()) {
                        own.model.update(cx, |model, cx| _ = model.redo(cx));
                    } else {
                        strike("shift-cmd-z", window, cx);
                    }
                }))
            })
    }
}

/// Presses a key for the page. Later, because an action is on its way through the window right now.
fn strike(key: &'static str, window: &mut Window, cx: &mut gpui::App) {
    if let Ok(key) = Keystroke::parse(key) {
        window.defer(cx, move |window, cx| _ = window.dispatch_keystroke(key, cx));
    }
}

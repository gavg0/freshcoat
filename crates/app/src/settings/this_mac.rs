//! Opening at login, the menu bar item, the sounds, the accent, and leaving the desktop alone.

use std::rc::Rc;

use freshcoat_desktop::LoginItemStatus;
use freshcoat_model::{Navigator, WallpaperModel};
use freshcoat_ui::{
    button, divider, fg, mono, panel,
    sound::{self, Silence},
    space, text, toggle,
};
use gpui::{Context, Entity, IntoElement, ParentElement, Render, Styled, Subscription, Task, Window, div, px};

use super::{
    Outside,
    login::Login,
    parts::{PAD, every, is_on_top, row, swap},
};

pub struct ThisMac {
    model: Entity<WallpaperModel>,
    navigator: Entity<Navigator>,
    login: Rc<dyn Login>,
    status: LoginItemStatus,
    /// Why no sound is heard although they are on.
    silence: Option<Silence>,
    asks: Task<()>,
    _watch: ([Subscription; 3], Task<()>),
}

impl ThisMac {
    pub fn new(
        model: Entity<WallpaperModel>,
        navigator: Entity<Navigator>,
        login: Rc<dyn Login>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let watch = [
            cx.observe(&model, |_, _, cx| cx.notify()),
            cx.observe(&navigator, |own, _, cx| own.look(cx)),
            // Back from System Settings.
            cx.observe_window_activation(window, |own, _, cx| own.look(cx)),
        ];
        let (status, watch) = (login.status(), (watch, every(5, cx, Self::look)));
        let mut own = Self { model, navigator, login, status, silence: None, asks: Task::ready(()), _watch: watch };
        own.ask_silence(cx);
        own
    }

    fn ask_silence(&mut self, cx: &mut Context<Self>) {
        let asked = (cx.default_global::<Outside>().silence)();
        self.asks = cx.spawn(async move |own, cx| {
            let silence = asked.await;
            _ = own.update(cx, |own, cx| {
                if own.silence != silence {
                    own.silence = silence;
                    cx.notify();
                }
            });
        });
    }

    pub fn look(&mut self, cx: &mut Context<Self>) {
        if !is_on_top(&self.model, &self.navigator, cx) {
            return;
        }
        let status = self.login.status();
        if status != self.status {
            self.status = status;
            cx.notify();
        }
        self.ask_silence(cx);
    }

    fn open_at_login(&mut self, on: bool, cx: &mut Context<Self>) {
        if let Err(problem) = self.login.set(on) {
            let text = format!("macOS didn't change that: {problem}");
            self.model.update(cx, |model, cx| model.show_problem(text, cx));
        }
        self.look(cx);
        cx.notify();
    }

    fn login_row(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let note = match self.status {
            LoginItemStatus::Off => "Off: after a restart your pictures wait until you open Freshcoat",
            LoginItemStatus::On => "Quietly, without a window, so your pictures go on changing",
            LoginItemStatus::NeedsApproval => "Switched off in System Settings, under Login Items",
            LoginItemStatus::Unknown => "Move Freshcoat to the Applications folder first",
        };
        let control = if self.status == LoginItemStatus::NeedsApproval {
            let login = self.login.clone();
            button("login-list", "Open Login Items").small().on_click(move |_, _, _| login.open_list()).into_any_element()
        } else {
            let own = cx.weak_entity();
            toggle("login", self.status == LoginItemStatus::On)
                .disabled(self.status == LoginItemStatus::Unknown)
                .on_change(move |on, _, cx| _ = own.update(cx, |own, cx| own.open_at_login(on, cx)))
                .into_any_element()
        };
        row("login-note", "Open at login", note, control)
    }

    fn menu_bar_row(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let shows = self.model.read(cx).has_menu_bar_item();
        let note = if shows {
            "What is on, Skip and your collections, at the top right"
        } else {
            "Off: Freshcoat goes on unseen. Open it again to get its window back, and end it there with ⌥⌘Q."
        };
        let model = self.model.clone();
        let control = toggle("menu-bar", shows).on_change(move |on, _, cx| model.update(cx, |model, cx| model.set_menu_bar_item(on, cx)));
        row("menu-bar-note", "Show in the menu bar", note, control)
    }

    fn sounds_row(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let has = self.model.read(cx).has_sounds();
        let silence = self.silence.filter(|_| has);
        let note = match silence {
            _ if !has => "Off: nothing in Freshcoat makes a sound",
            None => "Buttons click, sliders tick and dice rattle, at the volume of your alerts",
            Some(Silence::Mac) => "Silent: sound effects of the user interface are off in System Settings, under Sound",
            Some(Silence::AirPlay) => "Silent over AirPlay, where a click would come too late",
        };
        let model = self.model.clone();
        let control = toggle("sounds", has).in_vain(silence.is_some()).on_change(move |on, _, cx| {
            model.update(cx, |model, cx| model.set_sounds(on, cx));
            sound::switch(on, cx);
        });
        row("sounds-note", "Sounds", note, control)
    }

    fn accent_row(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let model = self.model.read(cx);
        let follows = model.accent_follows();
        let note = if !follows {
            "Off: Freshcoat suggests an accent that fits, and you decide"
        } else if model.running(None).is_none() {
            "Starts with the first wallpaper you set in Freshcoat"
        } else {
            "Follows the picture on the main display. Switch it off and your own accent is back."
        };
        let now = model.accent().map_or("Multicolour".to_owned(), |accent| accent.title().to_owned());
        let title = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(10.0))
            .child("Match the accent colour to the wallpaper")
            .child(mono(text::META).text_color(fg().opacity(0.6)).child(swap("accent-now", format!("{now} now"))));
        let model = self.model.clone();
        let control = toggle("accent", follows).on_change(move |on, _, cx| model.update(cx, |model, cx| model.set_accent_follows(on, cx)));
        row("accent-note", title, note, control)
    }

    fn alone_row(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let model = self.model.read(cx);
        let (is_set, has_own) = (model.state().has_something_set(), model.has_own_wallpaper());
        let (note, label) = match (is_set, has_own) {
            (true, _) => ("What is up stays until you choose another", "Leave it alone"),
            (_, true) => ("Freshcoat leaves it alone. Its last picture is still up", "Put my wallpaper back"),
            _ => ("Freshcoat leaves it alone until you set a picture or a collection", "Left alone"),
        };
        let model = self.model.clone();
        let control = button("alone", label)
            .small()
            .disabled(!is_set && !has_own)
            .on_click(move |_, _, cx| model.update(cx, |model, cx| if is_set { model.stop(cx) } else { model.put_own_back(cx) }));
        row("alone-note", "My desktop", note, control)
    }
}

impl Render for ThisMac {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        panel()
            .flex()
            .flex_col()
            .gap(px(space::M))
            .p(px(PAD))
            .child(self.login_row(cx))
            .child(divider())
            .child(self.menu_bar_row(cx))
            .child(divider())
            .child(self.sounds_row(cx))
            .child(divider())
            .child(self.accent_row(cx))
            .child(divider())
            .child(self.alone_row(cx))
    }
}

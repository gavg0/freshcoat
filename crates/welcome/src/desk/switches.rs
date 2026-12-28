//! Two switches of Settings, for whoever wants them right away.

use std::time::Duration;

use freshcoat_desktop::LoginItemStatus;
use freshcoat_model::{LockScreenRefusal, LockScreenState, WallpaperModel};
use freshcoat_ui::{FADE, Follow, Motion, button, divider, fg, motion::grow, panel, sans, space, text, toggle};
use gpui::{
    AnyElement, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Render, SharedString, Styled, Subscription,
    Task, Window, div, px,
};

use crate::LoginSwitch;

const LOGIN_ITEMS: &str = "x-apple.systempreferences:com.apple.LoginItems-Settings.extension";

pub struct Switches {
    model: Entity<WallpaperModel>,
    login: LoginSwitch,
    status: LoginItemStatus,
    is_shown: bool,
    is_window_seen: bool,
    looking: Option<Task<()>>,
    _watch: [Subscription; 3],
}

impl Switches {
    pub fn new(model: Entity<WallpaperModel>, login: LoginSwitch, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let own = cx.weak_entity();
        let watch = [
            window.observe_window_visibility(move |seen, _, cx| _ = own.update(cx, |own, cx| own.window_seen(seen.is_visible(), cx))),
            cx.observe(&model, |_, _, cx| cx.notify()),
            // Back from System Settings.
            cx.observe_window_activation(window, |own, _, cx| {
                if own.looking.is_some() {
                    own.look(cx);
                }
            }),
        ];
        let is_window_seen = window.is_visible();
        Self { model, login, status: LoginItemStatus::Off, is_shown: false, is_window_seen, looking: None, _watch: watch }
    }

    /// Asks macOS while they can be seen, and not before.
    pub fn show(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.is_shown = shown;
        self.look_or_rest(cx);
    }

    /// Hidden, covered, in the Dock or on another Space nobody sees them.
    pub fn window_seen(&mut self, is_seen: bool, cx: &mut Context<Self>) {
        self.is_window_seen = is_seen;
        self.look_or_rest(cx);
    }

    fn look_or_rest(&mut self, cx: &mut Context<Self>) {
        let looks = self.is_shown && self.is_window_seen;
        if looks == self.looking.is_some() {
            return;
        }
        self.looking = looks.then(|| {
            self.look(cx);
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(5)).await;
                    if this.update(cx, Self::look).is_err() {
                        return;
                    }
                }
            })
        });
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        let status = (self.login.status)();
        if status != self.status {
            self.status = status;
            cx.notify();
        }
    }

    pub fn status(&self) -> LoginItemStatus {
        self.status
    }

    pub fn open_at_login(&mut self, on: bool, cx: &mut Context<Self>) {
        if let Err(problem) = (self.login.set)(on) {
            let text = format!("macOS didn't change that: {problem}");
            self.model.update(cx, |model, cx| model.show_problem(text, cx));
        }
        self.look(cx);
        cx.notify();
    }

    pub fn move_on_lock_screen(&mut self, on: bool, cx: &mut Context<Self>) {
        self.model.update(cx, |model, cx| model.set_moves_on_lock_screen(on, cx));
    }

    fn login_row(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let note = match self.status {
            LoginItemStatus::Off | LoginItemStatus::On => None,
            LoginItemStatus::NeedsApproval => Some("Switched off in System Settings.".into()),
            LoginItemStatus::Unknown => Some("Works once Freshcoat is in your Applications folder.".into()),
        };
        let control = if self.status == LoginItemStatus::NeedsApproval {
            button("login-list", "Open").small().on_click(|_, _, cx| cx.open_url(LOGIN_ITEMS)).into_any_element()
        } else {
            let own = cx.weak_entity();
            toggle("login", self.status == LoginItemStatus::On)
                .disabled(self.status == LoginItemStatus::Unknown)
                .on_change(move |on, _, cx| _ = own.update(cx, |own, cx| own.open_at_login(on, cx)))
                .into_any_element()
        };
        row("login-row", "Open at login", note, control, window, cx)
    }

    fn lock_screen_row(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let model = self.model.read(cx);
        let on = model.moves_on_lock_screen();
        let state = &model.lock_screen().state;
        let (note, can) = (lock_screen_note(on, state), *state != LockScreenState::NotInstalled);
        let own = cx.weak_entity();
        let control = toggle("lock-screen", can && on)
            .disabled(!can)
            .on_change(move |on, _, cx| _ = own.update(cx, |own, cx| own.move_on_lock_screen(on, cx)));
        row("lock-screen-row", "Moves on the lock screen", note, control, window, cx)
    }
}

/// What it still needs, if it can't work yet.
pub fn lock_screen_note(on: bool, state: &LockScreenState) -> Option<SharedString> {
    match state {
        LockScreenState::NotInstalled => Some("Works once Freshcoat is in your Applications folder.".into()),
        LockScreenState::NotStarted if on => Some("macOS hasn't started it yet. Settings can try again.".into()),
        LockScreenState::Refused(why) if on => Some(match why {
            LockScreenRefusal::Picked(None) => "Another wallpaper was set on this Mac.".into(),
            LockScreenRefusal::Picked(Some(app)) => {
                format!("{app} set another wallpaper. Switch that off there, then use Freshcoat again in Settings.").into()
            }
            LockScreenRefusal::SwitchedOff => "Freshcoat is switched off in System Settings, under Extensions.".into(),
            LockScreenRefusal::OtherCopy(_) => "macOS uses another copy of Freshcoat. Settings can show it.".into(),
            LockScreenRefusal::Full => "There is no room left on this Mac's disk.".into(),
            LockScreenRefusal::Because(why) => why.clone().into(),
        }),
        _ => None,
    }
}

impl Render for Switches {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Closed under the glass: on a loud picture the small words have to be read.
        panel()
            .strong()
            .radius(16.0)
            .flex()
            .flex_col()
            .gap(px(space::S))
            .p(px(space::M))
            .text_color(fg())
            .child(self.lock_screen_row(window, cx))
            .child(divider())
            .child(self.login_row(window, cx))
    }
}

fn row(
    id: &'static str,
    title: &'static str,
    note: Option<SharedString>,
    control: impl IntoElement,
    window: &mut Window,
    cx: &mut Context<Switches>,
) -> AnyElement {
    let note = grow((id, 1usize), words(id, note.unwrap_or_default(), window, cx));
    let title = sans(text::BODY).font_weight(FontWeight::MEDIUM).child(title);
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(space::M))
        .child(div().flex_1().min_w_0().child(title).child(sans(text::LABEL).text_color(fg().opacity(0.66)).child(note)))
        .child(control)
        .into_any_element()
}

struct Words {
    shown: SharedString,
    seen: Follow,
}

/// A line that says something else after the old words have gone. Nothing to say takes no room.
fn words(id: &'static str, line: SharedString, window: &mut Window, cx: &mut Context<Switches>) -> impl IntoElement + use<> {
    let first = line.clone();
    let state = window.use_keyed_state((id, 0usize), cx, |_, _| Words { shown: first, seen: Follow::new(1.0, FADE) });
    state.update(cx, |state, _| {
        if state.shown == line {
            state.seen.to_with(1.0, FADE);
        } else {
            state.seen.to_with(0.0, Motion::Ease(0.1));
        }
        let mut seen = state.seen.now(window);
        if state.shown != line && !state.seen.is_moving() {
            state.shown = line;
            state.seen.to_with(1.0, FADE);
            seen = state.seen.now(window);
        }
        let words = div().opacity(seen);
        if state.shown.is_empty() { words } else { words.child(state.shown.clone()) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lock_screen_says_what_it_needs_and_nothing_else() {
        let refused = LockScreenState::Refused("Another app holds it.".into());
        for state in [LockScreenState::Off, LockScreenState::Starting, LockScreenState::On { playing: true }] {
            assert_eq!(lock_screen_note(true, &state), None);
        }
        assert_eq!(lock_screen_note(true, &refused).as_deref(), Some("Another app holds it."));
        assert!(lock_screen_note(true, &LockScreenState::NotStarted).is_some());
        let picked = |app: Option<&str>| LockScreenState::Refused(LockScreenRefusal::Picked(app.map(str::to_owned)));
        assert_eq!(lock_screen_note(true, &picked(None)).as_deref(), Some("Another wallpaper was set on this Mac."));
        assert!(lock_screen_note(true, &picked(Some("Bright Walls"))).is_some_and(|note| note.starts_with("Bright Walls set another")));
        assert!([LockScreenState::NotStarted, refused].iter().all(|state| lock_screen_note(false, state).is_none()));
        assert!([true, false].iter().all(|on| lock_screen_note(*on, &LockScreenState::NotInstalled).is_some()));
    }
}

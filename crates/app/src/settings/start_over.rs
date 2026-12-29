//! Freshcoat as on a new Mac: everything it keeps goes into the Trash.

use std::time::Duration;

use freshcoat_model::WallpaperModel;
use freshcoat_ui::{Icon, button, panel, space};
use gpui::{Context, Entity, IntoElement, ParentElement, Render, Styled, Task, Window, div, px};

use super::{
    Outside,
    parts::{PAD, row},
};
use crate::{ask::Ask, shell::Shell};

/// Until macOS has your own wallpaper up again, also where the lock screen's extension drew it.
const GIVES_BACK: Duration = Duration::from_secs(4);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum State {
    #[default]
    Before,
    /// Somebody has to say it a second time.
    Asks,
    Going,
}

pub struct StartOver {
    model: Entity<WallpaperModel>,
    state: State,
    going: Option<Task<()>>,
}

impl StartOver {
    pub fn new(model: Entity<WallpaperModel>, _: &mut Context<Self>) -> Self {
        Self { model, state: State::Before, going: None }
    }

    fn turn(&mut self, state: State, cx: &mut Context<Self>) {
        self.state = state;
        cx.notify();
    }

    fn go(&mut self, cx: &mut Context<Self>) {
        if self.state != State::Asks {
            return;
        }
        self.turn(State::Going, cx);
        let outside = cx.default_global::<Outside>();
        let (login, start_over) = (outside.login.clone(), outside.start_over.clone());
        // What macOS shows must not hang on files that go.
        self.model.update(cx, |model, cx| {
            model.put_own_back(cx);
            model.set_moves_on_lock_screen(false, cx);
            // It offers to undo what is only the beginning.
            model.dismiss_notice(cx);
        });
        self.going = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(GIVES_BACK).await;
            let stands_by = start_over();
            this.update(cx, |own, cx| match stands_by {
                Ok(()) => {
                    login.set(false).ok();
                    cx.global::<Shell>().asks.tell(Ask::Quit);
                }
                Err(error) => {
                    own.model.update(cx, |model, cx| model.show_problem(format!("Nothing was thrown away: {error}"), cx));
                    own.turn(State::Before, cx);
                }
            })
            .ok();
        }));
    }
}

impl Render for StartOver {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let note = match self.state {
            State::Before => "Deletes all pictures, collections, photos, settings and copies, and opens like on a new Mac",
            State::Asks => {
                "Everything goes into the Trash, where you can still get it back until you empty it. Your own wallpaper comes back \
                 where Freshcoat knows it."
            }
            State::Going => "Putting your own wallpaper back. Freshcoat opens again in a moment.",
        };
        let control = match self.state {
            State::Before => div().child(
                button("start-over", "Reset…").small().icon(Icon::Trash).on_click(cx.listener(|own, _, _, cx| own.turn(State::Asks, cx))),
            ),
            State::Asks => div()
                .flex()
                .gap(px(space::XS))
                .child(button("start-over-now", "Delete everything").small().main().on_click(cx.listener(|own, _, _, cx| own.go(cx))))
                // Last, so a double click on "Reset…" ends here.
                .child(button("start-over-not", "Keep it").small().on_click(cx.listener(|own, _, _, cx| {
                    own.turn(State::Before, cx);
                }))),
            State::Going => div().child(button("start-over-on", "Resetting…").small().disabled(true)),
        };
        let title = if self.state == State::Asks { "Delete everything?" } else { "Reset Freshcoat" };
        panel().p(px(PAD)).child(row("start-over-note", title, note, control))
    }
}

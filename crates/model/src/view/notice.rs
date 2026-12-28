use freshcoat_ui::{Button, Presence, SNAPPY, button, fg, ground, hot, panel, sans, space, text};
use gpui::{
    App, ElementId, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div,
    prelude::FluentBuilder, px,
};

use crate::{Notice, WallpaperModel};

/// Where a page wants its notices.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Spot {
    /// What the page has at the bottom of the window. Notices sit above it.
    pub inset: f32,
    pub place: Place,
}

/// Where between left and right. A column has a left edge and a width, and a notice is never wider than it.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Place {
    #[default]
    Middle,
    ColumnStart(f32, f32),
    ColumnEnd(f32, f32),
}

/// The model's notice, coming up from the bottom of the window and going down again.
#[derive(IntoElement)]
pub(super) struct NoticeBar {
    model: Entity<WallpaperModel>,
    spot: Spot,
}

impl NoticeBar {
    pub fn new(model: &Entity<WallpaperModel>, spot: Spot) -> Self {
        Self { model: model.clone(), spot }
    }
}

/// The notices for something that covers a page: `inset` is what it has at the bottom of the window.
pub fn notices(model: &Entity<WallpaperModel>, inset: f32) -> impl IntoElement + use<> {
    NoticeBar::new(model, Spot { inset, place: Place::Middle })
}

struct Shown(Vec<(Notice, Presence)>);

impl Shown {
    fn follow(&mut self, notice: Option<&Notice>) {
        for (shown, presence) in &mut self.0 {
            presence.show(notice.is_some_and(|notice| notice.id == shown.id));
        }
        if let Some(notice) = notice {
            // The same id with other words, as while something is prepared, stays the same bar. It can come back while another
            // one leaves, and then it is in front of that.
            let known = self.0.iter().position(|(shown, _)| shown.id == notice.id).map(|at| self.0.remove(at).1);
            self.0.push((notice.clone(), known.unwrap_or_else(|| Presence::entering(SNAPPY))));
        }
        self.0.retain(|(_, presence)| !presence.is_gone());
    }
}

/// How far below its place it starts: its own height and the gap under it.
const WAY: f32 = 64.0;

impl RenderOnce for NoticeBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let notice = self.model.read(cx).notice().cloned();
        // A page that opens while a notice is up has it from its first frame.
        let state = window.use_keyed_state("notice", cx, |_, _| {
            Shown(notice.iter().map(|notice| (notice.clone(), Presence::new(true, SNAPPY))).collect())
        });
        let shown: Vec<_> = state.update(cx, |state, _| {
            state.follow(notice.as_ref());
            state.0.iter_mut().map(|(notice, presence)| (notice.clone(), presence.now(window), presence.is_shown())).collect()
        });
        let Spot { inset, place } = self.spot;
        let bottom = inset + if inset == 0.0 { 28.0 } else { if matches!(place, Place::ColumnStart(..)) { 8.0 } else { 14.0 } };
        let model = self.model;
        div().absolute().inset_0().children(shown.into_iter().map(move |(notice, there, stays)| {
            let bar = bar(&notice, stays, place != Place::Middle, &model);
            div()
                .absolute()
                .bottom(px(bottom - WAY * (1.0 - there)))
                .flex()
                .opacity(there.min(1.0))
                .map(|el| match place {
                    Place::ColumnStart(x, width) => el.left(px(x)).w(px(width)),
                    Place::ColumnEnd(x, width) => el.left(px(x)).w(px(width)).justify_end(),
                    Place::Middle => el.left_0().right_0().px(px(space::XL)).justify_center(),
                })
                .child(bar)
        }))
    }
}

fn bar(notice: &Notice, stays: bool, is_narrow: bool, model: &Entity<WallpaperModel>) -> impl IntoElement + use<> {
    let press = |name: &'static str, label: &Option<SharedString>, which: usize| {
        let (model, id) = (model.clone(), notice.id);
        let button = button(ElementId::NamedInteger(name.into(), id), label.clone()?).small();
        Some(button.when(stays, |el| el.on_click(move |_, _, cx| model.update(cx, |model, cx| model.press_notice(id, which, cx)))))
    };
    let main = press("notice", &notice.action, 0).map(Button::main);
    let other = press("other", &notice.other, 1);
    let (has_action, has_two) = (main.is_some(), other.is_some());
    // Two buttons leave a column no room for the words beside them.
    let is_stacked = is_narrow && has_two;
    let words = div()
        .flex()
        .items_center()
        .gap(px(14.0))
        .min_w_0()
        .when(notice.is_problem, |el| el.child(div().flex_none().size(px(8.0)).rounded_full().bg(hot())))
        .child(
            sans(text::BODY)
                .min_w_0()
                .py(px(8.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(fg())
                .line_clamp(4)
                .child(notice.text.clone()),
        );
    let actions = has_action.then(|| div().flex_none().flex().gap(px(space::XS)).children(other).children(main));
    // Solid under the glass: it can land on a name or on buttons, and those must not show through.
    div().relative().max_w(px(760.0)).min_w_0().occlude().rounded(px(24.0)).bg(ground()).child(
        panel()
            .strong()
            .radius(24.0)
            .min_h(px(48.0))
            .flex()
            .map(|el| {
                // The words bring 8 of their own above and below them.
                if is_stacked { el.flex_col().gap(px(4.0)).p(px(16.0)).pt(px(8.0)) } else { el.items_center().gap(px(14.0)).pl(px(20.0)) }
            })
            .when(!is_stacked, |el| el.pr(px(if has_action { 8.0 } else { 20.0 })))
            .child(words)
            .children(actions),
    )
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;
    use crate::fixtures::Fixture;

    #[test]
    fn other_words_for_the_same_notice_stay_in_its_bar() {
        let notice = |id, text: &'static str| {
            let mut notice = Notice::default();
            (notice.id, notice.text) = (id, text.into());
            notice
        };
        let mut shown = Shown(Vec::new());
        shown.follow(Some(&notice(1, "Preparing, 10 %")));
        shown.follow(Some(&notice(1, "Preparing, 40 %")));
        let words = |shown: &Shown| shown.0.iter().map(|(notice, _)| notice.text.to_string()).collect::<Vec<_>>();
        assert_eq!(words(&shown), ["Preparing, 40 %"]);
        let mut shown = Shown([notice(1, "Preparing, 40 %"), notice(2, "Deleted")].map(|own| (own, Presence::new(true, SNAPPY))).into());
        shown.follow(Some(&notice(1, "Preparing, 50 %")));
        assert_eq!(words(&shown), ["Deleted", "Preparing, 50 %"], "in front of the one that leaves");
    }

    #[gpui::test]
    fn a_click_is_for_the_notice_it_was_made_on(cx: &mut TestAppContext) {
        let model = cx.update(|cx| Fixture { has_mac_wallpapers: false, ..Default::default() }.fresh(cx));
        model.update(cx, |model, cx| {
            model.show_with("Deleted", "Undo", cx, |model, cx| model.show("Back", cx));
            let first = model.notice().unwrap().id;
            model.show_with("Added", "Undo", cx, |model, cx| model.show("Out again", cx));
            let second = model.notice().unwrap().id;
            model.press_notice(first, 0, cx);
            assert_eq!(model.notice().unwrap().text, "Added");
            model.press_notice(second, 0, cx);
            assert_eq!(model.notice().unwrap().text, "Out again");
        });
    }
}

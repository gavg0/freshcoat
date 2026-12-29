//! A newer version: what is new in it, and the one click that gets it.

use freshcoat_ui::{FADE, Follow, Icon, SNAPPY, button, fg, hot, look, motion::grow, poster, sans, space, text};
use freshcoat_update::{Line, PAGE, Release, Step};
use gpui::{
    Context, Entity, FontWeight, IntoElement, ParentElement, Render, SharedString, Styled, Window, div, prelude::FluentBuilder, px,
    relative,
};

use super::{library::size, parts::swap};
use crate::updates::{Getting, Updates};

/// So many lines are there at once. The rest comes with a click.
const FEW: usize = 6;

const BAR: f32 = 4.0;

pub struct News {
    updates: Entity<Updates>,
    /// What it showed last, while it closes.
    last: Option<Release>,
    shows_all: bool,
    part: Follow,
    bar: Follow,
}

struct Said {
    note: SharedString,
    is_problem: bool,
}

impl News {
    pub fn new(updates: Entity<Updates>, cx: &mut Context<Self>) -> Self {
        cx.observe(&updates, |_, _, cx| cx.notify()).detach();
        Self { updates, last: None, shows_all: false, part: Follow::new(0.0, SNAPPY), bar: Follow::new(0.0, FADE) }
    }

    fn said(&self, release: &Release, cx: &Context<Self>) -> Said {
        let updates = self.updates.read(cx);
        let own = updates.own();
        let problem = |text: String| Said { note: text.into(), is_problem: true };
        let plain = |text: String| Said { note: text.into(), is_problem: false };
        match updates.getting_newer() {
            Some(Getting::Failed(why)) => problem(format!("{why} {own} goes on as before.")),
            Some(Getting::On(Step::Loading(_))) => plain("Loading".into()),
            Some(Getting::On(Step::Checking)) => plain("Checking that it is ours and runs on this Mac".into()),
            Some(Getting::Leaving) => plain("Freshcoat opens again in a moment".into()),
            None => match updates.went_back() {
                Some(why) => problem(format!("{why}, so {own} is back.")),
                None => plain(format!("{}, then Freshcoat opens again. Your library stays as it is.", size(release.size))),
            },
        }
    }

    fn control(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let updates = self.updates.read(cx);
        let own = self.updates.clone();
        let get = move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| own.update(cx, |updates, cx| updates.get(cx));
        match updates.getting_newer() {
            Some(Getting::On(step)) => {
                let own = self.updates.clone();
                button("stop", "Stop")
                    .disabled(*step == Step::Checking)
                    .on_click(move |_, _, cx| own.update(cx, |updates, cx| updates.stop(cx)))
            }
            Some(Getting::Leaving) => button("stop", "Restarting…").disabled(true),
            Some(Getting::Failed(_)) => button("get", "Try again").main().on_click(get),
            None if updates.went_back().is_some() => button("get", "Try again").on_click(get),
            None => button("get", "Install and restart").main().on_click(get),
        }
    }

    fn lines(&self, release: &Release, cx: &Context<Self>) -> impl IntoElement + use<> {
        let line = |line: &Line| match line {
            Line::Title(words) => sans(text::LABEL).pt(px(space::XXS)).font_weight(FontWeight::SEMIBOLD).child(words.clone()),
            Line::Text(words) => sans(text::LABEL).text_color(fg().opacity(0.86)).child(words.clone()),
            Line::Item(words) => sans(text::LABEL)
                .flex()
                .gap(px(10.0))
                .text_color(fg().opacity(0.86))
                .child(div().flex_none().mt(px(7.0)).size(px(4.0)).rounded_full().bg(hot()))
                .child(div().flex_1().min_w_0().child(words.clone())),
        };
        let lines = |lines: &[Line]| div().flex().flex_col().gap(px(6.0)).children(lines.iter().map(line));
        let (few, rest) = release.notes.split_at(few(&release.notes));
        let label = if self.shows_all { "Less" } else { "All that is new" };
        let more =
            button("more", label).small().quiet().icon_after(if self.shows_all { Icon::ChevronUp } else { Icon::ChevronDown }).on_click(
                cx.listener(|own, _, _, cx| {
                    own.shows_all = !own.shows_all;
                    cx.notify();
                }),
            );
        div().flex().flex_col().child(lines(few)).when(!rest.is_empty(), |el| {
            el.child(grow("rest", div().pt(px(6.0)).child(lines(rest))).shown(self.shows_all))
                .child(div().pt(px(space::XS)).ml(px(-8.0)).flex().child(more))
        })
    }

    fn body(&mut self, release: &Release, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let getting = self.updates.read(cx).getting_newer().cloned();
        let is_fine_by_hand = matches!(&getting, Some(Getting::Failed(why)) if why.is_fine_by_hand());
        let part = match getting {
            Some(Getting::On(Step::Loading(part))) => part as f32,
            Some(Getting::On(Step::Checking) | Getting::Leaving) => 1.0,
            _ => 0.0,
        };
        let is_on = matches!(getting, Some(Getting::On(_) | Getting::Leaving));
        // It begins at nothing again, unseen.
        if self.bar.at() <= 0.0 {
            self.part.snap(0.0);
        }
        if is_on {
            self.part.to(part);
        }
        self.bar.to(if is_on { 1.0 } else { 0.0 });
        let (part, bar) = (self.part.now(window).clamp(0.0, 1.0), self.bar.now(window));
        let said = self.said(release, cx);
        // Beside the words: they change softly, and a number that runs would only blur.
        let percent = match &getting {
            Some(Getting::On(Step::Loading(part))) => Some(format!("{:.0}%", part * 100.0)),
            _ => None,
        };
        let has_failed = said.is_problem;
        // In the smallest window the longest button still stands beside it.
        let size = if window.viewport_size().width < px(1200.0) { text::STAT } else { text::HEADING };
        let title = div()
            .flex()
            .items_end()
            .gap(px(8.0))
            .child(poster(release.version.to_string(), size, 118.0))
            .child(poster(if has_failed { "failed" } else { "is here" }, text::UNIT, 118.0).color(fg().opacity(0.62)));
        let note = sans(text::LABEL).text_color(if said.is_problem { hot() } else { fg().opacity(0.68) });
        div()
            .mt(px(space::M))
            .p(px(space::M))
            .rounded(px(look::TALL_RADIUS))
            .bg(fg().opacity(0.055))
            .flex()
            .flex_col()
            .gap(px(space::M))
            .child(div().flex().flex_wrap().items_center().justify_between().gap(px(space::M)).child(title).child(self.control(cx)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        // A line that becomes the bar.
                        div().h(px(BAR)).flex().items_center().child(
                            div()
                                .h(px(1.0 + (BAR - 1.0) * bar))
                                .w_full()
                                .rounded_full()
                                .bg(fg().opacity(0.12))
                                .child(div().h_full().w(relative(part)).rounded_full().bg(hot().opacity(bar))),
                        ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(space::M))
                            .child(
                                note.flex_1()
                                    .min_w_0()
                                    .flex()
                                    .gap(px(space::XXS))
                                    .child(grow("news-note", swap("said", said.note)))
                                    .children(percent),
                            )
                            .when(is_fine_by_hand, |el| {
                                let page = button("page", "Get it by hand").small().quiet().icon(Icon::Link).tip(PAGE);
                                // As high as the line beside it, so nothing moves when it comes.
                                el.child(div().my(px(-8.0)).child(page.on_click(|_, _, cx| cx.open_url(PAGE))))
                            }),
                    ),
            )
            .when(!release.notes.is_empty(), |el| el.child(self.lines(release, cx)))
    }
}

/// How many are there before the click: never just one less than all, and no title without its first line.
fn few(lines: &[Line]) -> usize {
    match lines {
        lines if lines.len() <= FEW + 1 => lines.len(),
        lines if matches!(lines[FEW - 1], Line::Title(_)) => FEW - 1,
        _ => FEW,
    }
}

impl Render for News {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let newer = self.updates.read(cx).newer().cloned();
        let is_shown = newer.is_some();
        self.last = newer.or(self.last.take());
        let body = match self.last.clone() {
            Some(release) => self.body(&release, window, cx).into_any_element(),
            None => div().into_any_element(),
        };
        grow("news", body).shown(is_shown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_few_lines_end_well() {
        let item = || Line::Item("A line".into());
        assert_eq!(few(&[item(), item()]), 2);
        assert_eq!(few(&vec![item(); FEW + 1]), FEW + 1, "a click for one line is a click too many");
        assert_eq!(few(&vec![item(); FEW + 2]), FEW);
        let mut lines = vec![item(); FEW + 4];
        lines[FEW - 1] = Line::Title("Fixed".into());
        assert_eq!(few(&lines), FEW - 1, "a title stays with what it is about");
    }
}

//! Exactly the settings of what is on top, as rows, and what each of them does.

use freshcoat_kit::{IntervalSetup, Mode};
use freshcoat_model::{Moving, Route, WallpaperModel, words::mode_icon};
use freshcoat_render::MacAccent;
use freshcoat_ui::{
    Follow, Icon, SNAPPY, Segmented, button, fg, hot, poster,
    poster::{BASELINE, CAPITAL, HEIGHT, WIDTH, poster_width},
    sans, segment, segmented, step, toggle,
};
use freshcoat_wall::{
    Swap,
    parts::{dot, pt, text_width},
};
use gpui::{
    AnyElement, App, Context, Div, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, Styled, Window, div,
    prelude::FluentBuilder, px, relative,
};

use crate::{
    layout::Layout,
    page::LibraryPage,
    top::{
        known::{Fits, Known, Row, places},
        stands::Still,
    },
};

/// The line under a label, fading over into the next.
pub(super) struct Line {
    label: Swap<&'static str>,
    said: Swap<Option<String>>,
    has: Follow,
    /// It says that something is wrong.
    warns: Follow,
}

impl Line {
    fn new(label: &'static str, note: Option<String>) -> Self {
        Self {
            label: Swap::new(label),
            has: Follow::new(f32::from(note.is_some()), SNAPPY),
            said: Swap::new(note),
            warns: Follow::new(0.0, SNAPPY),
        }
    }
}

const STEP: f32 = 42.0;
const MOVES: &str = "Moves on the lock screen";

impl LibraryPage {
    /// How high the settings are and which rows they have, before anything is drawn.
    pub(crate) fn know(&mut self, layout: &Layout, cx: &mut Context<Self>) {
        let taken = self.top.taken.as_ref();
        self.top.known = Known::of(self.model.read(cx), &self.shown, &self.top.known, taken);
        self.top.known.has_helped = self.has_helped(self.top.known.stands.is_some(), cx);
        self.top.high = places(&self.top.known.rows(self.shown.what), layout).1;
    }

    pub(super) fn settings(&mut self, layout: &Layout, moves: bool, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let known = self.top.known.clone();
        let rows = known.rows(self.shown.what);
        let (places, _) = places(&rows, layout);
        let is_other = moves && rows != self.top.row_keys;
        let ends = |column: f64| places.iter().rev().find(|(_, place)| place.x == column).map(|(row, _)| *row);
        let ends = [ends(0.0), places.iter().map(|(_, place)| place.x).find(|x| *x > 0.0).and_then(ends)];
        self.top.row_keys = rows;
        let items = places.into_iter().map(|(row, place)| (row, place, ())).collect();
        let seen = self.top.rows.follow(items, is_other, window);
        let mut parts = Vec::with_capacity(seen.len());
        for one in seen {
            let is_live = one.index.is_some();
            let row = one.key;
            let inside = if row == Row::Displays {
                self.small_displays(layout, one.at, window, cx)
            } else {
                self.setting(row, &known, layout, window, cx)
            };
            let line = (is_live && !ends.contains(&Some(row)))
                .then(|| div().absolute().left_0().right_0().bottom_0().h(px(1.0)).bg(fg().opacity(0.13)));
            let place = div()
                .id(ElementId::NamedInteger("row".into(), row as u64))
                .absolute()
                .left(pt(layout.settings.x + one.at.x))
                .top(pt(layout.settings.y + one.at.y))
                .w(pt(one.at.width))
                .h(pt(one.at.height))
                .opacity(one.shown)
                .child(inside)
                .children(line)
                // A row that leaves is only to be seen.
                .when(!is_live, |el| el.child(div().id("gone").absolute().inset_0().occlude()));
            parts.push(place.into_any_element());
        }
        parts
    }

    fn setting(&mut self, row: Row, known: &Known, layout: &Layout, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let is_short = !layout.is_wide;
        let note = known.note(row, is_short || layout.settings.width < 500.0);
        let label = match row {
            Row::Changes => "Changes",
            Row::Every => "A new one every",
            Row::Random => "In random order",
            Row::Screens | Row::Displays => "Screens",
            Row::LockScreen if self.is_tight(known, layout, window) => "Lock screen",
            Row::LockScreen => MOVES,
            Row::Dark => "Only dark ones in dark mode",
            Row::Accent => "macOS accent colour",
        };
        let (size, quiet) = if is_short { (16.0, 13.0) } else { (19.0, 14.0) };
        let line = self.top.lines.entry(row).or_insert_with(|| Line::new(label, note.clone()));
        line.has.to(f32::from(note.is_some()));
        line.warns.to(f32::from(row == Row::LockScreen && known.said_still().is_some()));
        let labels = line.label.follow(&label, window);
        let (has, said, warns) = (line.has.now(window), line.said.follow(&note, window), line.warns.now(window).clamp(0.0, 1.0));
        let share = known.moving.as_ref().filter(|_| row == Row::LockScreen).and_then(|moving| match moving {
            Moving::Soon { share, .. } => *share,
            _ => None,
        });
        let film = share.map(|share| {
            let full = div().h_full().w(relative(share.clamp(0.04, 1.0))).rounded(px(2.0)).bg(hot());
            div().flex_none().w(px(44.0)).h(px(4.0)).rounded(px(2.0)).bg(fg().opacity(0.16)).child(full)
        });
        let lines = said.into_iter().filter_map(|(words, shown)| {
            let line = sans(quiet).absolute().left_0().top_0().w_full().truncate().text_color(fg().opacity((0.72 + 0.22 * warns) * shown));
            words.map(|words| line.child(words))
        });
        let under = div().absolute().left_0().right_0().bottom_0().h(px(quiet + 6.0)).opacity(has).flex().items_center().gap(px(8.0));
        let sign = (warns > 0.0).then(|| div().flex_none().w(px(8.0 * warns)).opacity(warns).child(dot(8.0)));
        let under = under.children(sign).children(film).child(div().relative().flex_1().h(px(quiet + 5.0)).children(lines));
        // Without a line under it the label stands in the middle.
        let (high, below) = (size * 1.3, (quiet + 8.0) * has);
        let labels = labels.into_iter().map(|(label, shown)| {
            let line = sans(size).absolute().left_0().top_0().w_full().line_height(px(high));
            line.font_weight(FontWeight::SEMIBOLD).truncate().opacity(shown).child(label)
        });
        let words = div().relative().flex_1().min_w_0().h(px(high + below)).child(under).children(labels);
        let control = self.control(row, known, is_short, cx);
        div().size_full().flex().items_center().gap(px(16.0)).child(words).child(control).into_any_element()
    }

    /// Whether its label gives way to what helps beside it.
    fn is_tight(&self, known: &Known, layout: &Layout, window: &Window) -> bool {
        let Some(still) = known.said_still() else { return false };
        let (is_short, hides) = (!layout.is_wide, layout.is_wide && still.only.is_none());
        let help = text_width(help_label(still, is_short), 13.0, FontWeight::MEDIUM, window) + 26.0 + if hides { 36.0 } else { 0.0 };
        let label = text_width(MOVES, if is_short { 16.0 } else { 19.0 }, FontWeight::SEMIBOLD, window);
        label + 16.0 + help + 12.0 + 44.0 > layout.settings.width
    }

    fn control(&mut self, row: Row, known: &Known, is_short: bool, cx: &mut Context<Self>) -> AnyElement {
        let page = cx.weak_entity();
        let act = move |f: fn(&mut Self, &mut Context<Self>)| {
            let page = page.clone();
            move |_: &mut Window, cx: &mut App| _ = page.update(cx, f)
        };
        match row {
            Row::Changes => {
                let page = cx.weak_entity();
                let modes = Mode::ALL.map(|mode| {
                    let part = segment(mode.title());
                    if is_short { part } else { part.icon(mode_icon(mode)) }
                });
                let at = Mode::ALL.iter().position(|mode| *mode == known.mode).unwrap_or(usize::MAX);
                let pick = move |at: usize, _: &mut Window, cx: &mut App| {
                    page.update(cx, |own, cx| own.set_mode(Mode::ALL[at], cx)).ok();
                };
                sized(segmented("mode", modes, at, pick), is_short).into_any_element()
            }
            Row::Every => {
                let (value, size) = (known.interval.short(), if is_short { 24.0 } else { 30.0 });
                // As wide as the widest of them, so the buttons stay under the mouse while the number changes.
                let widest = IntervalSetup::STEPS.iter().map(|minutes| poster_width(&IntervalSetup::new(*minutes).short(), size, WIDTH));
                let room = widest.fold(poster_width(&value, size, WIDTH), f32::max);
                let (first, last) = (IntervalSetup::STEPS[0], IntervalSetup::STEPS[IntervalSetup::STEPS.len() - 1]);
                let now = known.interval.minutes;
                let round = if is_short { 34.0 } else { STEP };
                let down = size * (HEIGHT - 2.0 * BASELINE + CAPITAL);
                let number = div().w(px(room)).flex().justify_center().pt(px(down)).child(poster(value, size, WIDTH));
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(4.0))
                    .child(step("less", Icon::Minus, now <= first, act(|own, cx| own.step_interval(-1, cx))).size(round))
                    .child(number.opacity(if known.pictures > 1 { 1.0 } else { 0.55 }))
                    .child(step("more", Icon::Plus, now >= last, act(|own, cx| own.step_interval(1, cx))).size(round))
                    .into_any_element()
            }
            Row::Random => {
                let can = known.pictures > 2 || known.interval.random;
                let own = toggle("random", known.interval.random).disabled(!can);
                let own = if can { own } else { own.tip("With three pictures or more") };
                own.on_change(cx.processor_of(|own, on, cx| own.set_random(on, cx))).into_any_element()
            }
            Row::Screens | Row::Displays => {
                let page = cx.weak_entity();
                let all = if known.displays == 2 && known.unplugged == 0 { "Same on both" } else { "Same on all" };
                let pick = move |at: usize, _: &mut Window, cx: &mut App| {
                    page.update(cx, |own, cx| own.set_each(at == 1, cx)).ok();
                };
                let own = sized(segmented("screens", [all, "One each"], usize::from(known.is_each), pick), is_short);
                freshcoat_model::tip_on("library/each", (&self.model, &self.navigator), own).into_any_element()
            }
            Row::LockScreen => {
                let own = toggle("lock screen", known.moves && known.can_move).disabled(!known.can_move).in_vain(known.stands.is_some());
                let own = if known.can_move { own } else { own.tip("Move Freshcoat to the Applications folder first") };
                let own = own.on_change(cx.processor_of(|own, on, cx| own.change(cx, |model, cx| model.adjust_lock_screen(on, cx))));
                let help = known.said_still().map(|still| self.help(still, is_short, cx));
                div().flex().flex_none().items_center().gap(px(12.0)).children(help).child(own).into_any_element()
            }
            Row::Dark => {
                let can = known.can_be_dark();
                let own = toggle("dark only", known.dark_only).disabled(!can);
                let own = match known.dark_text().filter(|_| !known.dark_only) {
                    Some(text) => own.tip(text),
                    None => own,
                };
                own.on_change(cx.processor_of(|own, on, cx| own.set_dark_only(on, cx))).into_any_element()
            }
            Row::Accent => self.accent_control(known, cx),
        }
    }

    /// What helps when nothing moves although it should.
    fn help(&self, still: &Still, is_short: bool, cx: &mut Context<Self>) -> Div {
        let takes_back = still.can_use_again();
        let display = still.only.as_ref().map(|(id, _)| id.clone());
        let own = button("help", help_label(still, is_short)).small().on_click(cx.listener(move |own, _, _, cx| {
            if takes_back {
                own.use_lock_screen_again(display.as_deref(), cx);
            } else {
                own.open(Route::Settings, cx);
            }
        }));
        let own = if takes_back && is_short { own.tip("Use Freshcoat again") } else { own };
        let hide = (!is_short && still.only.is_none()).then(|| {
            let hide = button("hide", "Hide this").icon(Icon::Xmark).icon_only().small().quiet();
            hide.on_click(cx.listener(|own, _, _, cx| own.change(cx, WallpaperModel::dismiss_moving)))
        });
        div().flex().flex_none().items_center().gap(px(4.0)).child(own).children(hide)
    }

    fn accent_control(&self, known: &Known, cx: &mut Context<Self>) -> AnyElement {
        let Some((accent, fits)) = known.accent else { return div().into_any_element() };
        let (color, title) = (accent.color(), accent.title());
        let dot = div().flex_none().size(px(16.0)).rounded_full().bg(Rgba { r: color.r, g: color.g, b: color.b, a: 1.0 });
        let row = div().flex().flex_none().items_center().gap(px(10.0)).child(dot);
        if fits != Fits::Could {
            return row.child(sans(15.0).font_weight(FontWeight::MEDIUM).child(title)).into_any_element();
        }
        let hide = button("not now", "Don't suggest it for this picture").icon(Icon::Xmark).icon_only().small().quiet();
        row.child(button("accent", format!("Use {title}")).on_click(cx.listener(move |own, _, _, cx| own.use_accent(accent, cx))))
            .child(hide.on_click(cx.listener(|own, _, _, cx| own.change(cx, WallpaperModel::dismiss_accent))))
            .into_any_element()
    }

    pub fn use_accent(&mut self, accent: MacAccent, cx: &mut Context<Self>) {
        self.top.taken = self.shown.slot.clone();
        self.change(cx, |model, cx| model.use_accent(accent, cx));
        self.renew(cx);
    }
}

fn help_label(still: &Still, is_short: bool) -> &'static str {
    match (still.can_use_again(), is_short) {
        (true, true) => "Use again",
        (true, false) => "Use Freshcoat again",
        (false, _) => "See why",
    }
}

fn sized(own: Segmented, is_short: bool) -> Segmented {
    if is_short { own.bright().tight() } else { own.bright().tall() }
}

/// For what a switch does to the page.
trait OnPage {
    fn processor_of(
        &self,
        f: impl Fn(&mut LibraryPage, bool, &mut Context<LibraryPage>) + 'static,
    ) -> impl Fn(bool, &mut Window, &mut App) + 'static;
}

impl OnPage for Context<'_, LibraryPage> {
    fn processor_of(
        &self,
        f: impl Fn(&mut LibraryPage, bool, &mut Context<LibraryPage>) + 'static,
    ) -> impl Fn(bool, &mut Window, &mut App) + 'static {
        let page = self.weak_entity();
        move |on, _, cx| _ = page.update(cx, |own, cx| f(own, on, cx))
    }
}

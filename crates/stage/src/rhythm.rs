//! The panel's first row: the rhythm and its controls at the left, the accent and Add pictures at the right.

use std::{cell::Cell, rc::Rc};

use freshcoat_kit::{IntervalSetup, Mode, SunLight, WallpaperCollection};
use freshcoat_model::{DarkText, words::mode_icon};
use freshcoat_ui::{
    FADE, Follow, Icon, Many, Presence, SANS, SNAPPY, button, fg, look, motion::smoothstep, muted, poster, poster_width, sans, segment,
    segmented, step, swatch, text,
};
use gpui::{
    AnyElement, App, Context, Div, IntoElement, ParentElement, SharedString, Styled, TextRun, Window, canvas, div, font,
    prelude::FluentBuilder, px,
};

use crate::{
    day,
    frame::ROW,
    page::{Scene, StagePage},
    parts::swap,
};

/// The controls of one rhythm. They fade over when it changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Part {
    Single,
    Interval,
    Sun,
    /// The light you clicked.
    Light(SunLight),
    /// One stays, so there is no rhythm.
    Stays,
    /// Several pictures are chosen.
    Chosen,
}

pub(crate) struct Rhythm {
    parts: Many<Part>,
    /// The width of the number, and how much it is there.
    number: Follow,
    hour: Follow,
    /// The number means something: there is more than one picture to change.
    runs: Follow,
    accent: Option<(freshcoat_kit::RGB, SharedString)>,
    accent_shown: Follow,
    accent_words: Follow,
    /// How wide the controls of the rhythm run, and the modes before them.
    used: Rc<Cell<f32>>,
    modes: Rc<Cell<f32>>,
    /// The button at the right glides to the width of what it says.
    add: Follow,
    unfold: Presence,
    is_accent_wanted: bool,
    /// What stays and how many are chosen, also while that goes.
    stays: String,
    chosen: usize,
}

impl Rhythm {
    /// What the controls between the modes and the buttons at the right have.
    pub fn room(&self, scene: &Scene) -> f32 {
        scene.frame.room() - self.modes.get() - self.right() - 2.0 * BETWEEN
    }

    fn right(&self) -> f32 {
        self.add.target() + if self.unfold.is_shown() { UNFOLD } else { 0.0 }
    }

    /// What is left free for the accent when there is one to suggest.
    pub fn accent_room(&self, window: &Window) -> f32 {
        let name = self.accent.as_ref().filter(|_| self.is_accent_wanted).map(|(_, name)| name);
        name.map_or(0.0, |name| ACCENT + text_width(&format!("Use {name}"), window) + BETWEEN)
    }
}

impl Default for Rhythm {
    fn default() -> Self {
        Self {
            parts: Many::new(FADE),
            number: Follow::new(0.0, SNAPPY),
            hour: Follow::new(0.0, SNAPPY),
            runs: Follow::new(1.0, FADE),
            accent: None,
            accent_shown: Follow::new(0.0, FADE),
            accent_words: Follow::new(0.0, SNAPPY),
            used: Rc::default(),
            modes: Rc::default(),
            add: Follow::new(0.0, SNAPPY),
            unfold: Presence::new(false, SNAPPY),
            is_accent_wanted: false,
            stays: String::new(),
            chosen: 0,
        }
    }
}

const NUMBER: f32 = 26.0;
const STEP: f32 = 30.0;
pub(crate) const NARROW: f32 = 1220.0;

const BETWEEN: f32 = 20.0;
/// The accent's dot, its two buttons and the line after them, without the name of the color.
const ACCENT: f32 = 146.0;
/// The button that unfolds the row, with the gap to the next one.
const UNFOLD: f32 = ROW + 8.0;

/// Measures what it lies in. The width is known one frame late, so a change asks for another.
fn measures(width: &Rc<Cell<f32>>) -> impl IntoElement + use<> {
    let width = width.clone();
    let measure = move |bounds: gpui::Bounds<gpui::Pixels>, window: &mut Window, _: &mut App| {
        let wide = f32::from(bounds.size.width);
        if (width.replace(wide) - wide).abs() > 0.5 {
            window.on_next_frame(|window, _| window.refresh());
        }
    };
    canvas(measure, |_, (), _, _| {}).absolute().inset_0()
}

pub(crate) fn text_width(words: &str, window: &Window) -> f32 {
    let run = TextRun { len: words.len(), font: font(SANS), color: fg(), background_color: None, underline: None, strikethrough: None };
    window.text_system().layout_line(words, px(text::BODY), &[run], None).width.into()
}

pub(crate) fn quiet(words: impl IntoElement) -> Div {
    sans(text::BODY).whitespace_nowrap().text_color(fg().opacity(0.72)).child(words)
}

/// A number in poster type whose capitals stand in the middle of the row.
fn number(words: String, room: f32) -> Div {
    let down = NUMBER * (freshcoat_ui::poster::HEIGHT - 2.0 * freshcoat_ui::poster::BASELINE + freshcoat_ui::poster::CAPITAL);
    div().w(px(room)).flex().justify_center().pt(px(down)).child(poster(words, NUMBER, 118.0))
}

pub(crate) fn row() -> Div {
    div().h(px(ROW)).flex().items_center()
}

impl StagePage {
    pub(crate) fn first_row(&mut self, scene: &Scene, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let all = &scene.all;
        let stays = scene.stays.as_ref().map(|stays| stays.name(self.model.read(cx)));
        let is_staying = stays.is_some();
        if let Some(stays) = stays {
            self.rhythm.stays = stays;
        }
        if !self.chosen.is_empty() {
            self.rhythm.chosen = self.chosen.ids().len();
        }
        let part = match (all.mode, self.light) {
            _ if !self.chosen.is_empty() => Part::Chosen,
            (_, None) if is_staying => Part::Stays,
            (Mode::Single, _) => Part::Single,
            (Mode::Interval, _) => Part::Interval,
            (Mode::Sun, None) => Part::Sun,
            (Mode::Sun, Some(light)) => Part::Light(light),
        };
        let is_first = self.rhythm.parts.keys().next().is_none();
        self.rhythm.parts.enter(part, f32::from(is_first), 1.0);
        self.rhythm.parts.leave_others(&[part], 0.0);
        let (current, used) = (part, self.rhythm.used.clone());
        let parts: Vec<Part> = self.rhythm.parts.keys().copied().collect();
        let is_narrow = scene.frame.wide < NARROW;
        let shown: Vec<AnyElement> = parts
            .into_iter()
            .filter_map(|part| {
                let much = self.rhythm.parts.now(&part, window)?;
                // The one that goes is gone before the other comes.
                let much = smoothstep(0.45, 1.0, much);
                let inside = match part {
                    Part::Single => self.single_part(scene),
                    Part::Interval => self.interval_part(scene, window, cx),
                    Part::Sun => self.sun_part(scene, window, cx),
                    Part::Light(light) => self.light_part(light, scene, cx),
                    Part::Stays => self.stays_part(&self.rhythm.stays, cx),
                    Part::Chosen => self.chosen_part(self.rhythm.chosen, cx),
                };
                let is_this = part == current;
                let el = div().absolute().left_0().top_0().opacity(much).child(inside).children(is_this.then(|| measures(&used)));
                (much > 0.0).then(|| el.into_any_element())
            })
            .collect();
        let page = cx.entity();
        let modes = Mode::ALL.map(|mode| {
            let part = segment(mode.title());
            if is_narrow { part } else { part.icon(mode_icon(mode)) }
        });
        let picked = move |at: usize, _: &mut Window, cx: &mut App| page.update(cx, |own, cx| own.set_mode(Mode::ALL[at], cx));
        let buttons = self.right_buttons(scene, window, cx);
        let modes = segmented("mode", modes, all.mode as usize, picked);
        row()
            .absolute()
            .left(px(scene.frame.left()))
            .w(px(scene.frame.room()))
            .top(px(scene.frame.row()))
            .gap(px(BETWEEN))
            .child(div().relative().child(modes).child(measures(&self.rhythm.modes)))
            .child(div().relative().flex_1().h(px(ROW)).children(shown))
            .children(self.accent(scene, window, cx))
            .child(buttons)
            .into_any_element()
    }

    fn right_buttons(&mut self, scene: &Scene, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let is_open = self.library.open.is_shown();
        let label = match self.light {
            _ if is_open => "Done".to_owned(),
            _ if !scene.is_sun() => "Add pictures".to_owned(),
            _ if scene.is_empty() => "Choose a picture".to_owned(),
            Some(light) => format!("Change {}", light.title()),
            None => "Change picture".to_owned(),
        };
        let icon = if is_open {
            Icon::Checkmark
        } else if scene.is_sun() && !scene.is_empty() {
            Icon::Photo
        } else {
            Icon::Plus
        };
        let wide = text_width(&label, window).ceil() + 60.0;
        if self.rhythm.add.target() == 0.0 {
            self.rhythm.add.snap(wide);
        }
        self.rhythm.add.to(wide);
        let add = button("add", label)
            .icon(icon)
            .wide()
            .on_click(cx.listener(|own, _, _, cx| own.open_library(!own.library.open.is_shown(), cx)));
        self.rhythm.unfold.show(self.has_more(scene));
        let (unfold, is_unfolded) = (self.rhythm.unfold.now(window).clamp(0.0, 1.0), self.tiles.sheet.is_shown());
        let tip = if is_unfolded { "Back to one row".to_owned() } else { format!("Show all {}", scene.all.pictures.len()) };
        let sheet = button("unfold", tip)
            .icon(Icon::Grid)
            .icon_only()
            .on(is_unfolded)
            .on_click(cx.listener(|own, _, _, cx| own.unfold(!own.tiles.sheet.is_shown(), cx)));
        div()
            .flex()
            .flex_none()
            .when(unfold > 0.0, |el| el.child(div().w(px(UNFOLD * unfold)).flex_none().overflow_hidden().opacity(unfold).child(sheet)))
            .child(div().flex_none().w(px(self.rhythm.add.now(window))).child(add))
    }

    fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        let Some(stored) = self.stored(cx) else { return };
        self.model.update(cx, |model, cx| {
            let slot = model.slot_now(&stored);
            model.set_mode_of(mode, &stored, slot.as_ref(), cx);
        });
    }

    /// Saves another interval. What it is now is read anew, so a button that is held down goes on from there.
    fn change_interval(&mut self, cx: &mut Context<Self>, change: impl FnOnce(IntervalSetup) -> IntervalSetup) {
        let Some(stored) = self.stored(cx) else { return };
        let interval = change(stored.interval);
        if interval != stored.interval {
            self.model.update(cx, |model, cx| model.save_collection(&WallpaperCollection { interval, ..stored }, cx));
        }
    }

    fn single_part(&self, scene: &Scene) -> AnyElement {
        let words = match scene.all.pictures.len() {
            0 => "One picture that stays",
            1 => "Add more to choose from",
            _ => "Click a picture and it stays",
        };
        row().child(quiet(words)).into_any_element()
    }

    fn interval_part(&mut self, scene: &Scene, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (interval, waiting) = (scene.all.interval, &scene.waiting);
        let (total, waits) = (scene.all.pictures.len(), waiting.pictures.len());
        let runs = total - waits.min(total);
        let is_resting = total == 1 || (waiting.is_now && waits > 0 && runs == 1);
        self.rhythm.runs.to(f32::from(!is_resting));
        let is_narrow = scene.frame.wide < NARROW;
        let words = DarkText::every(total, runs, waiting.is_now, true);
        let short = interval.short();
        let room = &mut self.rhythm.number;
        let wide = poster_width(&short, NUMBER, 118.0);
        if room.target() == 0.0 {
            room.snap(wide);
        }
        room.to(wide);
        let wide = room.now(window);
        let page = cx.entity();
        let to = |change: fn(IntervalSetup) -> IntervalSetup| {
            let page = page.clone();
            move |_: &mut Window, cx: &mut App| page.update(cx, |own, cx| own.change_interval(cx, change))
        };
        let (first, last) = (IntervalSetup::STEPS[0], IntervalSetup::STEPS[IntervalSetup::STEPS.len() - 1]);
        let is_daily = interval.minutes >= 1440;
        self.rhythm.hour.to(f32::from(is_daily));
        let daily = self.rhythm.hour.now(window).clamp(0.0, 1.0);
        let clock = day::text(interval.day_start as f32);
        let hour_wide = poster_width("00:00", NUMBER, 118.0);
        let hour = div().w(px((hour_wide + 116.0) * daily)).h(px(ROW)).overflow_hidden().opacity(daily).child(
            row()
                .gap(px(10.0))
                .pl(px(10.0))
                .child(quiet("at"))
                .child(
                    step("earlier", Icon::Minus, false, to(|i| IntervalSetup { day_start: (i.day_start + 1410) % 1440, ..i })).size(STEP),
                )
                .child(number(clock, hour_wide))
                .child(step("later", Icon::Plus, false, to(|i| IntervalSetup { day_start: (i.day_start + 30) % 1440, ..i })).size(STEP)),
        );
        let random = button("random", "In random order").icon(Icon::Shuffle).small().on(interval.random).disabled(total < 3);
        let random = if is_narrow { random.icon_only() } else { random };
        let note = (waits > 0 && !is_narrow).then(|| {
            let words = DarkText::waiting(waits, runs, waiting.is_now);
            let lines: Vec<Div> = words.split('\n').map(|line| div().child(line.to_owned())).collect();
            sans(text::META).ml(px(4.0)).whitespace_nowrap().text_color(muted()).flex().flex_col().children(lines)
        });
        row()
            .gap(px(12.0))
            .child(quiet(swap("every", words)))
            .child(step("less", Icon::Minus, interval.minutes <= first, to(|interval| interval.stepped(-1))).size(STEP))
            .child(number(short, wide).opacity(0.5 + 0.5 * self.rhythm.runs.now(window)))
            .child(step("more-time", Icon::Plus, interval.minutes >= last, to(|interval| interval.stepped(1))).size(STEP))
            .when(daily > 0.0, |el| el.child(hour))
            .child(div().ml(px(4.0)).child(random.on_click(cx.listener(|own, _, _, cx| {
                own.change_interval(cx, |interval| IntervalSetup { random: !interval.random, ..interval });
            }))))
            .children(note)
            .into_any_element()
    }

    /// "Pink would fit as the accent". Only for the picture that is up on the main display, and never pushed.
    fn accent(&mut self, scene: &Scene, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let model = self.model.read(cx);
        let is_up = model.collection_showing(None).is_some_and(|showing| showing.id == self.id);
        let accent = model.accent_suggestion().filter(|_| is_up && !scene.is_empty());
        if let Some(accent) = accent {
            self.rhythm.accent = Some((accent.color(), accent.title().into()));
        }
        self.rhythm.is_accent_wanted = accent.is_some();
        let (color, name) = self.rhythm.accent.clone()?;
        let free = self.rhythm.room(scene) - self.rhythm.used.get() - 2.0 * BETWEEN;
        let least = ACCENT + text_width(&format!("Use {name}"), window);
        let words = format!("{name} would fit as the accent");
        let words_wide = text_width(&words, window).ceil() + 10.0;
        self.rhythm.accent_words.to(f32::from(free >= least + words_wide));
        let said = self.rhythm.accent_words.now(window).clamp(0.0, 1.0);
        // It's only a suggestion: what sets the rhythm goes first.
        self.rhythm.accent_shown.to(f32::from(accent.is_some() && free >= least));
        let much = self.rhythm.accent_shown.now(window);
        if much <= 0.0 {
            return None;
        }
        let color: gpui::Hsla = gpui::Rgba { r: color.r, g: color.g, b: color.b, a: 1.0 }.into();
        let use_it = button("use-accent", format!("Use {name}")).small().tip("For the whole Mac").on_click(cx.listener(|own, _, _, cx| {
            own.model.update(cx, |model, cx| {
                if let Some(accent) = model.accent_suggestion() {
                    model.use_accent(accent, cx);
                }
            });
        }));
        let not_now = button("not-accent", "Not for this picture").quiet().small().icon(Icon::Xmark).icon_only();
        let el = row()
            .flex_none()
            .opacity(much)
            .child(swatch("accent", color).dot(12.0).tip(words.clone()))
            .child(div().w(px(words_wide * said)).overflow_hidden().opacity(said).child(quiet(words).pl(px(10.0))))
            .child(
                div()
                    .ml(px(10.0))
                    .mr(px(10.0))
                    .flex()
                    .items_center()
                    .gap(px(2.0))
                    .child(use_it)
                    .child(not_now.on_click(cx.listener(|own, _, _, cx| own.model.update(cx, |model, cx| model.dismiss_accent(cx))))),
            )
            .child(div().w(px(1.0)).h(px(18.0)).bg(fg().opacity(0.14)));
        Some(el.into_any_element())
    }
}

const _: () = assert!(ROW == look::BUTTON);

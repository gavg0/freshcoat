//! A row that is its own slider: it fills from the left with the colours of the picture, and its name and value lie on it.

mod hand;
mod row;

use std::{ops::RangeInclusive, rc::Rc};

use gpui::{
    App, ElementId, FocusHandle, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div, px,
};

use super::{Paint, Phase, text_field};
use hand::Hand;
use row::{Look, Words};

pub(crate) use row::{HIGH, PAD, plate, well, words, write};
#[cfg(test)]
pub(crate) use {
    hand::{GIVES, give, meant, share_at},
    row::under,
};

type Format = Rc<dyn Fn(f32) -> String>;
type Snap = Rc<dyn Fn(f32) -> f32>;
type Parse = Rc<dyn Fn(&str) -> Option<f32>>;
type OnChange = Rc<dyn Fn(f32, Phase, &mut Window, &mut App)>;

/// Between two rows of a list.
pub const ROW_GAP: f32 = 5.0;

/// What a slider does, as it was asked for last.
struct Job {
    value: f32,
    scale: Scale,
    standard: Option<f32>,
    is_disabled: bool,
    swings: bool,
    nudge: f32,
    arrows: Option<FocusHandle>,
    snap: Option<Snap>,
    format: Format,
    parse: Option<Parse>,
    on_change: Option<OnChange>,
}

impl Job {
    fn at(&self, share: f32) -> f32 {
        self.held(self.scale.value(share))
    }
    fn held(&self, value: f32) -> f32 {
        let value = self.scale.held(value);
        self.snap.as_ref().map_or(value, |snap| snap(value))
    }
}

/// A name and its value on a row that fills. Pulled anywhere it follows the hand, a click goes there, and a click on the
/// value types it.
#[derive(IntoElement)]
pub struct Slider {
    id: ElementId,
    words: Words,
    paint: Paint,
    high: f32,
    job: Job,
}

pub fn slider(id: impl Into<ElementId>, value: f32, range: RangeInclusive<f32>) -> Slider {
    let scale = Scale { from: *range.start(), to: *range.end(), step: 0.0 };
    Slider {
        id: id.into(),
        words: Words::default(),
        paint: Paint::quiet(),
        high: HIGH,
        job: Job {
            value: if value.is_finite() { value } else { scale.from },
            nudge: (scale.to - scale.from) / 100.0,
            scale,
            standard: None,
            is_disabled: false,
            swings: true,
            arrows: None,
            snap: None,
            format: Rc::new(|value| format!("{value:.2}")),
            parse: None,
            on_change: None,
        },
    }
}

impl Slider {
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.words = Words::Value(label.into());
        self
    }
    /// A word at each end in place of a name and a number.
    pub fn ends(mut self, first: impl Into<SharedString>, last: impl Into<SharedString>) -> Self {
        self.words = Words::Ends(first.into(), last.into());
        self
    }
    /// What it fills with. Without a picture it stays quiet.
    pub fn paint(mut self, paint: Paint) -> Self {
        self.paint = paint;
        self
    }
    /// As high as what stands beside it, where it isn't in a list.
    pub fn high(mut self, high: f32) -> Self {
        self.high = high;
        self
    }
    /// Where a double click takes it.
    pub fn standard(mut self, standard: f32) -> Self {
        self.job.standard = Some(standard);
        self
    }
    /// Stops at every so many.
    pub fn step(mut self, step: f32) -> Self {
        self.job.scale.step = step;
        self.job.nudge = self.job.nudge.max(step);
        self
    }
    /// Whole numbers or steps of another kind, where nobody should see any.
    pub fn snap(mut self, f: impl Fn(f32) -> f32 + 'static) -> Self {
        self.job.snap = Some(Rc::new(f));
        self
    }
    /// How far an arrow key goes. Unless this is said: a hundredth of the way, or a step.
    pub fn nudge(mut self, by: f32) -> Self {
        self.job.nudge = by;
        self
    }
    /// The arrow keys move it while the mouse is on it and `focus` has the keys.
    pub fn arrows(mut self, focus: Option<FocusHandle>) -> Self {
        self.job.arrows = focus;
        self
    }
    /// A click says the new value at once, and only the row swings: for what is slow to follow.
    pub fn at_once(mut self) -> Self {
        self.job.swings = false;
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.job.is_disabled = disabled;
        self
    }
    pub fn format(mut self, f: impl Fn(f32) -> String + 'static) -> Self {
        self.job.format = Rc::new(f);
        self
    }
    /// What a typed value means. Unless this is said: its number, and a hundredth of it where `format` ends in "%".
    pub fn parse(mut self, f: impl Fn(&str) -> Option<f32> + 'static) -> Self {
        self.job.parse = Some(Rc::new(f));
        self
    }
    /// A hand or a swing says `Changing` for every value on its way, and `Done` once with the last.
    pub fn on_change(mut self, f: impl Fn(f32, Phase, &mut Window, &mut App) + 'static) -> Self {
        self.job.on_change = Some(Rc::new(f));
        self
    }
}

/// "54 %", "54", "-12°", "0,4": the number in it.
pub(crate) fn read(text: &str) -> Option<f32> {
    let plain = text.replace('\u{2212}', "-").replace(',', ".");
    let kept: String = plain.trim().trim_end_matches(|c: char| !c.is_ascii_digit() && c != '.').to_owned();
    kept.trim_start_matches('+').parse::<f32>().ok().filter(|value| value.is_finite())
}

#[derive(Clone)]
pub(crate) struct Scale {
    pub from: f32,
    pub to: f32,
    pub step: f32,
}

impl Scale {
    pub fn share(&self, value: f32) -> f32 {
        if self.to == self.from { 0.0 } else { ((value - self.from) / (self.to - self.from)).clamp(0.0, 1.0) }
    }
    pub fn value(&self, share: f32) -> f32 {
        self.held(self.from + (self.to - self.from) * share)
    }
    pub fn held(&self, value: f32) -> f32 {
        let value = if self.step > 0.0 { self.from + ((value - self.from) / self.step).round() * self.step } else { value };
        value.clamp(self.from.min(self.to), self.from.max(self.to))
    }
    /// Where the marks are: at every step if there are only a few, else at every tenth.
    pub fn marks(&self) -> usize {
        let steps = if self.step > 0.0 { ((self.to - self.from) / self.step).abs().round() as usize } else { 10 };
        if (2..=10).contains(&steps) { steps } else { 10 }
    }
}

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let job = Rc::new(self.job);
        let first = job.clone();
        let own = window.use_keyed_state(self.id.clone(), cx, |window, cx| Hand::new(first, window, cx));
        let (look, field) = own.update(cx, |own, cx| {
            own.take(job.clone());
            let share = own.shown(window);
            own.tick(share, cx);
            let value = if own.runs() { job.at(share) } else { job.value };
            let look = Look {
                share,
                hover: own.hover.now(window),
                grab: own.grab.now(window),
                types: own.types.now(window),
                stretch: own.stretch.now(window),
                seen: if job.is_disabled { 0.4 } else { 1.0 },
                marks: job.scale.marks(),
                paint: self.paint,
                value: (job.format)(value).into(),
                is_typing: own.typing.is_some(),
            };
            (look, own.typing.as_ref().map(|(field, _)| field.clone()))
        });
        div().id(self.id).relative().w_full().h(px(self.high)).child(row::row(own, self.words, look)).children(
            field.map(|field| div().absolute().top_0().bottom_0().right(px(row::WELL)).flex().items_center().child(text_field(&field))),
        )
    }
}

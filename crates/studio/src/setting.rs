use std::ops::RangeInclusive;

use freshcoat_kit::{Param, ParamStyle};
use freshcoat_ui::{Paint, Phase, segmented, slider};
use gpui::{AnyElement, App, ElementId, FocusHandle, IntoElement, Window};

#[derive(Clone, Debug, PartialEq)]
pub enum Style {
    Param(Param),
    Percent,
    /// 0.04 → "4"
    Hundredths,
    Whole,
    Number,
}

/// What the rows of the panel have in common.
#[derive(Clone)]
pub struct Rows {
    pub paint: Paint,
    /// Who has the keys while the arrows move the row under the mouse. None while they move something else.
    pub arrows: Option<FocusHandle>,
}

impl Default for Rows {
    fn default() -> Self {
        Self { paint: Paint::quiet(), arrows: None }
    }
}

/// A setting with a slider: a `Param` of the catalog, or one the Studio adds itself (grain, the text's size).
#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    pub id: &'static str,
    pub title: &'static str,
    pub range: RangeInclusive<f32>,
    /// None: a double click does nothing.
    pub standard: Option<f32>,
    pub style: Style,
}

impl From<&Param> for Setting {
    fn from(param: &Param) -> Self {
        Self {
            id: param.id,
            title: param.title,
            range: param.range.clone(),
            standard: Some(param.standard),
            style: Style::Param(param.clone()),
        }
    }
}

impl Setting {
    pub fn new(id: &'static str, title: &'static str, range: RangeInclusive<f32>, standard: impl Into<Option<f32>>, style: Style) -> Self {
        Self { id, title, range, standard: standard.into(), style }
    }

    pub fn text(&self, value: f32) -> String {
        let hundredths = (value * 100.0).round() as i64;
        match &self.style {
            Style::Param(param) => param.text(value),
            Style::Percent => format!("{hundredths} %"),
            Style::Hundredths => format!("{hundredths}"),
            Style::Whole => format!("{}", value.round() as i64),
            Style::Number => format!("{value:.2}"),
        }
    }

    pub fn snapped(&self, value: f32) -> f32 {
        let held = value.clamp(*self.range.start(), *self.range.end());
        match &self.style {
            Style::Param(param) => param.snapped(held),
            Style::Whole => held.round(),
            Style::Percent | Style::Hundredths => (held * 1000.0).round() / 1000.0,
            Style::Number => held,
        }
    }

    /// What you typed: "54 %", "54", "-12°", "0,4".
    pub fn read(&self, text: &str) -> Option<f32> {
        let plain = text.replace(',', ".").replace('\u{2212}', "-");
        let digits: String = plain.chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | '-')).collect();
        let number: f32 = digits.parse().ok()?;
        let is_share = match &self.style {
            Style::Percent | Style::Hundredths => true,
            Style::Param(param) => param.style == ParamStyle::Percent,
            Style::Whole | Style::Number => false,
        };
        Some(self.snapped(if is_share { number / 100.0 } else { number }))
    }

    /// What an arrow key adds, and whether that is a step to stop at.
    fn nudge(&self) -> (f32, bool) {
        match &self.style {
            Style::Whole => (1.0, true),
            Style::Param(param) => match param.style {
                ParamStyle::Whole | ParamStyle::Choice(_) => (1.0, true),
                ParamStyle::Degrees => (1.0, false),
                ParamStyle::Percent | ParamStyle::Number => (0.01, false),
            },
            Style::Percent | Style::Hundredths | Style::Number => (0.01, false),
        }
    }

    /// Its slider, or segments when it has named steps.
    pub fn control(
        &self,
        id: impl Into<ElementId>,
        value: f32,
        rows: &Rows,
        change: impl Fn(f32, Phase, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let id = id.into();
        if let Style::Param(Param { style: ParamStyle::Choice(names), title, .. }) = &self.style {
            let chosen = (value.round().max(0.0) as usize).min(names.len().saturating_sub(1));
            let picks = move |index: usize, window: &mut Window, cx: &mut App| change(index as f32, Phase::Done, window, cx);
            return segmented(id, names.iter().copied(), chosen, picks).label(*title).into_any_element();
        }
        let (by, is_step) = self.nudge();
        let (shows, reads, snaps) = (self.clone(), self.clone(), self.clone());
        let mut line = slider(id, value, self.range.clone())
            .label(self.title)
            .format(move |value| shows.text(value))
            .parse(move |text| reads.read(text))
            .snap(move |value| snaps.snapped(value))
            .paint(rows.paint)
            .arrows(rows.arrows.clone())
            .nudge(by)
            .on_change(change);
        if is_step {
            line = line.step(by);
        }
        if let Some(standard) = self.standard {
            line = line.standard(standard);
        }
        line.into_any_element()
    }
}

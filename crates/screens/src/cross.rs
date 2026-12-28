use std::sync::Arc;

use freshcoat_ui::{FADE, Presence, theme};
use gpui::{App, Div, ElementId, FontWeight, IntoElement, ParentElement, SharedString, Styled, TextRun, Window, div, px};

struct Crossing<T>(Vec<(T, Presence)>);

#[derive(Clone, Copy, PartialEq)]
pub enum From {
    Left,
    /// As wide as the room, so long text ends in dots.
    Fills,
}

/// Shows `value`; when it changes the old one fades out in place while the new one fades in. The room is the new one's.
pub fn cross<T: Clone + PartialEq + 'static, E: IntoElement>(
    id: impl Into<ElementId>,
    value: T,
    from: From,
    build: impl Fn(&T) -> E,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let id = ElementId::NamedChild(Arc::new(id.into()), "cross".into());
    let state = window.use_keyed_state(id, cx, |_, _| Crossing(vec![(value.clone(), Presence::new(true, FADE))]));
    let shown: Vec<(T, f32)> = state.update(cx, |Crossing(all), _| {
        if all.last().is_none_or(|(last, _)| *last != value) {
            let back = all.iter().position(|(old, _)| *old == value).map(|at| all.remove(at));
            all.iter_mut().for_each(|(_, there)| there.show(false));
            let (value, mut there) = back.unwrap_or((value, Presence::new(false, FADE)));
            there.show(true);
            all.push((value, there));
        }
        all.retain(|(_, there)| !there.is_gone());
        all.iter_mut().map(|(value, there)| (value.clone(), there.now(window))).collect()
    });
    let last = shown.len().saturating_sub(1);
    div().relative().children(shown.iter().enumerate().map(|(i, (value, there))| {
        let el = div().opacity(shown_at(*there)).child(build(value));
        match (i == last, from) {
            (true, From::Fills) => el.w_full(),
            (true, _) => el,
            (false, From::Fills) => el.absolute().top_0().left_0().w_full(),
            (false, From::Left) => el.absolute().top_0().left_0(),
        }
    }))
}

/// How strong something is in the middle of a change: the old one is mostly gone before the new one shows, since two
/// lines at half strength read as neither.
pub fn shown_at(there: f32) -> f32 {
    ((there - 0.35) / 0.65).clamp(0.0, 1.0)
}

/// How wide a line of Plex runs.
pub fn width_of(text: &str, size: f32, weight: FontWeight, window: &Window) -> f32 {
    measured(text, theme::SANS, size, weight, window)
}

/// The same for Plex Mono.
pub fn mono_width(text: &str, size: f32, window: &Window) -> f32 {
    measured(text, theme::MONO, size, FontWeight::NORMAL, window)
}

fn measured(text: &str, family: &'static str, size: f32, weight: FontWeight, window: &Window) -> f32 {
    let run = TextRun {
        len: text.len(),
        font: gpui::Font { weight, ..gpui::font(family) },
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    f32::from(window.text_system().layout_line(SharedString::from(text.to_owned()), px(size), &[run], None).width).ceil()
}

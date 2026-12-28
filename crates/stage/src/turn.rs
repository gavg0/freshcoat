//! Which light is up in a collection, until when, and what really changes next.

use freshcoat_kit::{Date, LightSpan, SunLight, WallpaperCollection};
use freshcoat_model::WallpaperModel;
use jiff::ToSpan;

use crate::stay::Stays;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Turn {
    pub light: SunLight,
    /// Night shows in place of this one.
    pub stands_in_for: Option<SunLight>,
    /// None: it looks the same all day.
    pub until: Option<Date>,
    pub next: Option<SunLight>,
}

/// The light that is on now: the real one on the desktop, or the one that would be.
fn now(collection: &WallpaperCollection, model: &WallpaperModel) -> (SunLight, Option<Date>) {
    let natural = model.schedule().light(&collection.sun, model.now());
    let Some(shown) = model.shown(collection) else { return (natural.light, Some(natural.end)) };
    let Some(until) = shown.until else {
        let stays = Stays::of(collection, model).and_then(|stays| stays.light);
        return (stays.unwrap_or(natural.light), None);
    };
    // With Skip the desktop can be ahead of the day.
    let span = days(collection, model, -1..=1).into_iter().find(|span| span.end == until);
    (span.map_or(natural.light, |span| span.light), Some(until))
}

fn days(collection: &WallpaperCollection, model: &WallpaperModel, days: std::ops::RangeInclusive<i64>) -> Vec<LightSpan> {
    let (schedule, today) = (model.schedule(), model.now().to_zoned_datetime(model.zone().clone()));
    days.filter_map(|day| today.checked_add(day.days()).ok()).flat_map(|day| schedule.lights(&collection.sun, day.timestamp())).collect()
}

/// The lights that Night replaces are Night, too, so they change nothing.
pub fn turn(collection: &WallpaperCollection, model: &WallpaperModel) -> Turn {
    let replaced = model.waiting(collection, false).lights;
    let name = |light: SunLight| if replaced.contains(&light) { SunLight::Night } else { light };
    let (up, end) = now(collection, model);
    let (light, stands_in_for) = (name(up), replaced.contains(&up).then_some(up));
    let Some(end) = end else { return Turn { light, stands_in_for, until: None, next: Some(up.next()) } };
    let next = days(collection, model, -1..=2).into_iter().find(|span| span.start >= end && name(span.light) != light);
    Turn { light, stands_in_for, until: next.map(|span| span.start), next: next.map(|span| span.light) }
}

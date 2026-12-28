use std::time::Duration;

use freshcoat_kit::{Mode, PictureID, PictureSlot, Showing, SunLight, WallpaperCollection};
use gpui::Context;

use crate::WallpaperModel;

/// What dark mode leaves out of a collection with its switch on. Nothing when none is dark: then all of them run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Waiting {
    /// Bright pictures, in the collection's order.
    pub pictures: Vec<PictureID>,
    /// Lights that show Night's picture instead.
    pub lights: Vec<SunLight>,
    /// Single: what stays up.
    pub up: Option<PictureID>,
    /// macOS is dark and the switch is on. Otherwise it is only shown while you point at the switch.
    pub is_now: bool,
}

impl WallpaperModel {
    /// `as_if`: also while macOS is light or the switch is off, as if both were on.
    pub fn waiting(&self, collection: &WallpaperCollection, as_if: bool) -> Waiting {
        let all = self.usable(collection);
        let is_now = self.is_dark() && all.dark_only;
        let up = |collection: &WallpaperCollection| collection.single.clone().or(collection.pictures.first().cloned());
        if !is_now && !as_if {
            return Waiting { up: up(&all), ..Waiting::default() };
        }
        let is_dark = |slot: &PictureSlot| self.slot_is_dark(slot) == Some(true);
        let dark = WallpaperCollection { dark_only: true, ..all.clone() }.in_dark(is_dark);
        // One that is still being measured isn't called bright yet.
        let is_measured = self.dark_count(&all).is_some();
        let is_bright = |slot: &PictureSlot| self.slot_is_dark(slot).map_or(is_measured, |dark| !dark);
        let mut waiting = Waiting { up: up(&dark), is_now, ..Waiting::default() };
        match all.mode {
            Mode::Sun => {
                let waits = |light: &SunLight| {
                    let own = all.sun_slot(*light);
                    dark.sun_slot(*light) != own && own.is_none_or(|own| is_bright(&own))
                };
                waiting.lights = SunLight::ALL.into_iter().filter(waits).collect();
            }
            Mode::Interval | Mode::Single if all.shows().iter().any(is_dark) => {
                waiting.pictures = all.pictures.iter().filter(|id| is_bright(&PictureSlot::new((*id).clone()))).cloned().collect();
            }
            Mode::Interval | Mode::Single => {}
        }
        waiting
    }

    /// The picture that stays up in Single, with a word about it. When dark mode keeps it waiting, that says so.
    pub fn keep_up(&mut self, id: &str, collection: &str, cx: &mut Context<Self>) {
        let Some(stored) = self.collection(collection).filter(|_| self.picture(id).is_some()) else { return };
        let mut copy = WallpaperCollection { mode: Mode::Single, single: Some(id.to_owned()), ..stored.clone() };
        if !copy.pictures.iter().any(|other| other == id) {
            copy.pictures.push(id.to_owned());
        }
        if copy == *stored {
            return;
        }
        let (was_single, name) = (stored.mode == Mode::Single, stored.name.clone());
        if !self.save_collection(&copy, cx) {
            return;
        }
        let what = self.picture(id).map(|picture| picture.name.clone()).unwrap_or_default();
        let is_on = self.is_showing(&Showing::Collection(copy.id.clone()));
        self.show_step(
            match (was_single, is_on) {
                (false, _) => format!("{name} stays on {what}"),
                (true, true) => format!("{what} is on now"),
                (true, false) => format!("{name} shows {what}"),
            },
            cx,
        );
        if !self.is_dark() || !copy.dark_only {
            return;
        }
        let (slot, collection) = (PictureSlot::new(id), collection.to_owned());
        if self.slot_is_dark(&slot).is_some() {
            return self.say_it_waits(&slot.picture, &collection, true, cx);
        }
        // Just made: its brightness is there in a moment.
        cx.spawn(async move |this, cx| {
            for _ in 0..40 {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                let asked = this.update(cx, |model, cx| {
                    let is_up = model.collection(&collection).is_some_and(|stored| stored.single.as_ref() == Some(&slot.picture));
                    let is_known = model.slot_is_dark(&slot).is_some();
                    if is_up && is_known {
                        model.say_it_waits(&slot.picture, &collection, false, cx);
                    }
                    !is_up || is_known
                });
                if asked.unwrap_or(true) {
                    return;
                }
            }
        })
        .detach();
    }

    /// `is_first`: it was chosen in this go, so Undo takes that back.
    fn say_it_waits(&mut self, id: &str, collection: &str, is_first: bool, cx: &mut Context<Self>) {
        let Some(stored) = self.collection(collection) else { return };
        let Some(up) = self.on_desktop(stored).single.filter(|up| up != id) else { return };
        let (Some(picture), Some(other)) = (self.picture(id), self.picture(&up)) else { return };
        let is_up = self.shown(stored).is_some_and(|now| now.slot.picture == up);
        let text = DarkText::waits(&picture.name, &other.name, is_up);
        if is_first { self.show_step(text, cx) } else { self.show(text, cx) }
    }
}

/// The sentences about "Only dark pictures in dark mode".
pub struct DarkText;

impl DarkText {
    /// Under the switch. `dark` of `total` pictures are dark, with the sun lights.
    pub fn row(mode: Mode, on: bool, dark: usize, total: usize, night_is_dark: bool) -> String {
        if total == 0 {
            return if mode == Mode::Sun { "No picture yet" } else { "No pictures yet" }.to_owned();
        }
        if mode == Mode::Sun {
            if dark == total {
                return "All lights are dark".to_owned();
            }
            let count = match dark {
                0 => "No light is dark".to_owned(),
                1 => format!("1 of {total} lights is dark"),
                _ => format!("{dark} of {total} lights are dark"),
            };
            return match (on, dark) {
                (false, _) => count,
                (true, 0) => format!("{count}, so dark mode changes nothing"),
                (true, _) if !night_is_dark => "Night isn't dark, so dark mode changes nothing".to_owned(),
                (true, 1) => "Only Night is dark, so dark mode shows it all day".to_owned(),
                (true, _) => format!("{count}, Night stands in for the others"),
            };
        }
        match dark {
            _ if dark == total => if total == 1 { "It is dark" } else { "All are dark" }.to_owned(),
            0 if total == 1 => format!("It isn't dark{}", if on { ", but it stays up" } else { "" }),
            0 if !on => "None is dark".to_owned(),
            0 if mode == Mode::Single => "None is dark, so the one you chose stays up".to_owned(),
            0 => "None is dark, so all take turns".to_owned(),
            1 => format!("1 of {total} is dark{}", if on && mode == Mode::Interval { ", so it stays up" } else { "" }),
            _ => format!("{dark} of {total} are dark"),
        }
    }

    /// Before the number of the interval. `runs` is how many take turns, `short` where there is little room.
    pub fn every(total: usize, runs: usize, is_now: bool, short: bool) -> &'static str {
        match runs {
            _ if total == 1 => "add another to change every",
            _ if runs == total => "a new picture every",
            2.. => "a dark picture every",
            _ if !is_now => "a new picture every",
            _ if short => "in light mode, every",
            _ => "when it is light, a new one every",
        }
    }

    /// After the number, on two lines.
    pub fn waiting(count: usize, runs: usize, is_now: bool) -> String {
        if runs == 1 {
            let text = if is_now { "only one is dark,\nit stays up until then" } else { "while macOS is dark\nthe only dark one stays up" };
            return text.to_owned();
        }
        let ones = if count == 1 { "1 bright one waits".to_owned() } else { format!("{count} bright ones wait") };
        if is_now { format!("{ones}\nuntil it is light again") } else { format!("while macOS is dark\n{ones}") }
    }

    /// `is_up`: the other one is on the desktop at this moment.
    pub fn waits(name: &str, other: &str, is_up: bool) -> String {
        if is_up {
            format!("{name} shows when macOS is light. Until then {other} stays up.")
        } else {
            format!("{name} shows when macOS is light, {other} while it is dark.")
        }
    }

    /// Single, under the picture's name.
    pub fn single(pointed: Option<&str>, chosen: Option<&str>, waiting: &Waiting, chosen_name: Option<&str>) -> String {
        if let Some(pointed) = pointed.filter(|_| pointed != chosen) {
            let waits = waiting.is_now && waiting.pictures.iter().any(|id| id == pointed);
            return if waits { "click to use it when it is light" } else { "click to use it" }.to_owned();
        }
        if waiting.up.as_deref() == chosen {
            return "stays until you change it".to_owned();
        }
        match (pointed, waiting.is_now) {
            (Some(_), _) => "shown when macOS is light".to_owned(),
            (None, true) => format!("until it is light{}", chosen_name.map(|name| format!(", then {name}")).unwrap_or_default()),
            (None, false) => "while macOS is dark".to_owned(),
        }
    }
}

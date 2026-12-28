//! How the videos behind the lock screen are made: how many ahead, what they may take, and when.

use freshcoat_desktop::has_battery;
use freshcoat_model::{Ahead, FilmSetup, Limit, Navigator, Rest, WallpaperModel};
use freshcoat_ui::{divider, segmented, space, toggle};
use gpui::{App, Context, Entity, IntoElement, ParentElement, Render, Styled, Subscription, Task, Window, div, prelude::FluentBuilder, px};

use crate::settings::{
    library::{size, weigh},
    parts::{every, is_on_top, row},
};

/// In gigabytes.
const ROOMS: [u64; 3] = [1, 3, 10];

pub struct Films {
    model: Entity<WallpaperModel>,
    navigator: Entity<Navigator>,
    /// What the videos take now.
    bytes: Option<u64>,
    measuring: Option<Task<()>>,
    _watch: ([Subscription; 2], Task<()>),
}

impl Films {
    pub fn new(model: Entity<WallpaperModel>, navigator: Entity<Navigator>, cx: &mut Context<Self>) -> Self {
        let watch = [cx.observe(&model, |_, _, cx| cx.notify()), cx.observe(&navigator, |own, _, cx| own.measure(cx))];
        let mut own = Self { model, navigator, bytes: None, measuring: None, _watch: (watch, every(5, cx, Self::measure)) };
        own.measure(cx);
        own
    }

    fn measure(&mut self, cx: &mut Context<Self>) {
        if self.measuring.is_some() || !is_on_top(&self.model, &self.navigator, cx) {
            return;
        }
        let folder = self.model.read(cx).folder.loops();
        let bytes = cx.background_executor().spawn(async move { weigh(&folder) });
        self.measuring = Some(cx.spawn(async move |this, cx| {
            let bytes = bytes.await;
            this.update(cx, |own, cx| {
                own.measuring = None;
                if own.bytes.replace(bytes) != Some(bytes) {
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    fn change(&self, change: fn(&mut FilmSetup, usize)) -> impl Fn(usize, &mut App) + use<> {
        let model = self.model.downgrade();
        move |picked, cx| {
            let set = |model: &mut WallpaperModel, cx: &mut Context<WallpaperModel>| {
                let mut setup = model.films();
                change(&mut setup, picked);
                model.set_films(setup, cx);
            };
            model.update(cx, set).ok();
        }
    }
}

/// "4 of 9 are ready."
pub(super) fn how_far(setup: &FilmSetup, ahead: Ahead, rest: Option<Rest>) -> String {
    let Ahead { ready, all, limit } = ahead;
    if !setup.whole_collections {
        return "One ahead, so the next picture moves right away.".into();
    }
    if all == 0 {
        return "Every picture of a collection, as soon as one runs.".into();
    }
    if ready >= all {
        return if all == 1 { "It is ready.".into() } else { format!("All {all} are ready.") };
    }
    let others = match rest {
        _ if limit == Some(Limit::Room) => format!(" There is no room for more in {} GB.", setup.room / FilmSetup::GIGABYTE),
        _ if limit == Some(Limit::Disk) => " This Mac's disk is nearly full, so the others wait.".into(),
        Some(Rest::Battery) => " The others wait until your Mac is plugged in.".into(),
        Some(Rest::LowPower) => " The others wait until Low Power Mode is off.".into(),
        Some(Rest::Hot) => " The others wait until your Mac has cooled down.".into(),
        None => " The others follow one by one.".into(),
    };
    format!("{ready} of {all} are ready.{others}")
}

pub(super) fn room_note(bytes: Option<u64>) -> String {
    match bytes {
        Some(bytes) if bytes > 0 => format!("They take {} now. The ones not seen the longest go first.", size(bytes)),
        _ => "When it is full, the ones not seen the longest go first.".into(),
    }
}

impl Render for Films {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.model.read(cx);
        let (setup, now) = (model.films(), model.lock_screen());
        let (far, room) = (how_far(&setup, now.ahead, now.rest), room_note(self.bytes));
        let ahead = self.change(|setup, picked| setup.whole_collections = picked == 1);
        let ahead =
            segmented("films-ahead", ["Next picture", "Whole collection"], usize::from(setup.whole_collections), move |at, _, cx| {
                ahead(at, cx);
            });
        let gigabytes = setup.room / FilmSetup::GIGABYTE;
        let at = ROOMS.iter().position(|room| *room >= gigabytes).unwrap_or(ROOMS.len() - 1);
        let rooms = self.change(|setup, picked| setup.room = ROOMS[picked] * FilmSetup::GIGABYTE);
        let rooms = segmented("films-room", ROOMS.map(|room| format!("{room} GB")), at, move |at, _, cx| rooms(at, cx));
        let plugged = self.change(|setup, picked| setup.only_plugged_in = picked == 1);
        let plugged = toggle("films-plugged", setup.only_plugged_in).on_change(move |on, _, cx| plugged(usize::from(on), cx));
        let when = if setup.only_plugged_in {
            "On battery new videos wait. The ones that are ready move all the same."
        } else {
            "Off: they are made on battery, too. One takes a minute or two."
        };
        div()
            .pt(px(space::M))
            .flex()
            .flex_col()
            .gap(px(space::M))
            .child(divider())
            .child(row("films-ahead-note", "Get videos ready for", far, ahead))
            .child(row("films-room-note", "Space for videos", room, rooms))
            .when(has_battery(), |el| el.child(row("films-plugged-note", "Make videos only while plugged in", when, plugged)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_how_far_the_videos_are_and_why_not_further() {
        let whole = FilmSetup { whole_collections: true, ..FilmSetup::default() };
        let of = |ready, all, limit, rest| how_far(&whole, Ahead { ready, all, limit }, rest);
        assert_eq!(how_far(&FilmSetup::default(), Ahead::default(), None), "One ahead, so the next picture moves right away.");
        assert_eq!(of(0, 0, None, None), "Every picture of a collection, as soon as one runs.");
        assert_eq!(of(4, 9, None, None), "4 of 9 are ready. The others follow one by one.");
        assert_eq!(of(4, 9, None, Some(Rest::Battery)), "4 of 9 are ready. The others wait until your Mac is plugged in.");
        // Nothing waits any more where nothing fits.
        assert_eq!(of(4, 9, Some(Limit::Room), None), "4 of 9 are ready. There is no room for more in 1 GB.");
        assert_eq!(of(4, 9, Some(Limit::Disk), None), "4 of 9 are ready. This Mac's disk is nearly full, so the others wait.");
        assert_eq!([of(9, 9, None, None), of(1, 1, None, None)], ["All 9 are ready.", "It is ready."]);
        assert_eq!(room_note(Some(412_000_000)), "They take 412 MB now. The ones not seen the longest go first.");
        assert_eq!(room_note(Some(0)), room_note(None));
    }
}

//! A video in the large view: it plays there, and a line says where it moves otherwise.

use freshcoat_kit::{Picture, PixelSize, Recipe, Size};
use freshcoat_model::{LiveView, LockScreenState, Moving, Stands, WallpaperModel};
use freshcoat_ui::{FADE, Follow, button, fg, sans, toggle};
use gpui::{AnyElement, App, AppContext, Context, Entity, FontWeight, IntoElement, ParentElement, Styled, Window, div, px};

use crate::{
    moving::Swap,
    parts::{pt, text_width},
    wall::Wall,
};

const STILL: [&str; 2] = ["Still on the desktop and on the lock screen", "Stands still"];
const MOVES: [&str; 2] = ["Still on the desktop, moves on the lock screen", "Moves on the lock screen"];
const PREPARED: [&str; 2] = ["Moves soon, its video is still being prepared", "Moves soon"];
const NO_ROOM: [&str; 2] = ["Can't move yet, this Mac needs 3 GB of free space for it", "Needs 3 GB of free space"];

/// What there is to say about a video and the lock screen.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Said {
    /// The longer way to say it first.
    pub words: [String; 2],
    pub is_on: bool,
    /// Freshcoat has a part of the lock screen at all.
    pub can: bool,
    /// It is on, and nothing moves.
    pub in_vain: bool,
    /// Another wallpaper was set, and one click takes it back.
    pub takes_back: bool,
}

impl Said {
    pub fn of(picture: &Picture, model: &WallpaperModel) -> Option<Self> {
        let recipe = &picture.recipe;
        let (is_there, is_preparing) = (model.video_seconds(recipe).is_some(), model.is_preparing(recipe));
        if !recipe.is_plain_photo() || model.is_missing(recipe) || !(is_there || is_preparing) {
            return None;
        }
        let can = model.lock_screen().state != LockScreenState::NotInstalled;
        let is_on = can && model.moves_on_lock_screen();
        let say = |words: [&str; 2]| Self { words: words.map(str::to_owned), is_on, can, in_vain: false, takes_back: false };
        if !is_on {
            return Some(say(STILL));
        }
        if !is_there {
            return Some(say(if model.is_out_of_room(recipe) { NO_ROOM } else { PREPARED }));
        }
        let moving = model.moving().filter(|moving| match moving {
            Moving::Soon { name, .. } | Moving::Waits { name, .. } | Moving::Now { name } | Moving::Stands(Stands::Film(name)) => {
                *name == picture.name
            }
            Moving::Stands(_) => true,
        });
        Some(match moving {
            Some(moving) => Self {
                words: moving.words(),
                in_vain: matches!(moving, Moving::Stands(_)),
                takes_back: moving == Moving::Stands(Stands::OtherApp(None)),
                ..say(MOVES)
            },
            None => say(MOVES),
        })
    }
}

pub(crate) struct Plays {
    live: Option<Entity<LiveView>>,
    /// How much of it lies over the still.
    shown: Follow,
    told: Option<(Recipe, bool)>,
    line: Follow,
    said: Option<Said>,
    words: Swap<String>,
}

impl Default for Plays {
    fn default() -> Self {
        let fade = || Follow::new(0.0, FADE);
        Self { live: None, shown: fade(), told: None, line: fade(), said: None, words: Swap::new(String::new()) }
    }
}

impl Plays {
    /// The view that plays and how much of it there is. The still lies under it, so nothing is empty meanwhile.
    pub fn follow(
        &mut self,
        picture: &Picture,
        (is_open, is_growing): (bool, bool),
        (room, radius): (Size, f32),
        model: &Entity<WallpaperModel>,
        window: &Window,
        cx: &mut Context<Wall>,
    ) -> Option<(Entity<LiveView>, f32)> {
        let known = model.read(cx);
        let recipe = &picture.recipe;
        let has_film = known.video_seconds(recipe).is_some() && recipe.is_plain_photo() && !known.is_missing(recipe);
        let aspect = known.main_display().size.aspect();
        if has_film && is_open && self.live.is_none() {
            self.live = Some(cx.new(|cx| LiveView::for_library(model, cx)));
        }
        let live = self.live.clone()?;
        if has_film {
            let high = (room.height.max(room.width / aspect) * f64::from(window.scale_factor())).round();
            let size = PixelSize::new((aspect * high) as u32, high as u32);
            let next = (recipe.clone(), is_open && !is_growing);
            let is_told = self.told.as_ref() == Some(&next);
            live.update(cx, |live, cx| {
                live.show_at(recipe, size, true, cx);
                live.set_radius(radius);
                if !is_told {
                    live.play(next.1, cx);
                }
            });
            self.told = Some(next);
        }
        self.shown.to(f32::from(has_film && live.read(cx).is_there()));
        let shown = self.shown.now(window);
        if !has_film && shown == 0.0 {
            (self.live, self.told) = (None, None);
            return None;
        }
        Some((live, shown))
    }

    /// The line with its switch, and how much room it takes at the right.
    pub fn line(&mut self, said: Option<Said>, room: f64, window: &Window, cx: &mut Context<Wall>) -> Option<(AnyElement, f64)> {
        let is_first = self.said.is_none();
        self.line.to(f32::from(said.is_some()));
        self.said = said.or(self.said.take());
        let shown = self.line.now(window);
        let Some(said) = self.said.clone().filter(|_| shown > 0.0) else {
            self.said = None;
            return None;
        };
        let words = said.words[usize::from(room < 860.0)].clone();
        if is_first {
            self.words = Swap::new(words.clone());
        }
        let wide = |words: &str| text_width(words, 16.0, FontWeight::MEDIUM, window).ceil();
        let width = wide(&words);
        let lines = self.words.follow(&words, window).into_iter().map(|(words, shown)| {
            sans(16.0).absolute().right_0().top_0().h_full().flex().items_center().opacity(shown).whitespace_nowrap().child(words)
        });
        let model = cx.weak_entity();
        let own = toggle("moves", said.is_on).disabled(!said.can).in_vain(said.in_vain);
        let own = if said.can { own } else { own.tip("Move Freshcoat to the Applications folder first") };
        let own = own.on_change(move |on, _, cx: &mut App| {
            model.update(cx, |wall, cx| wall.model.update(cx, |model, cx| model.adjust_lock_screen(on, cx))).ok();
        });
        let help = (said.takes_back && room >= 860.0).then(|| {
            let help = button("take back", "Use Freshcoat again").small();
            help.on_click(cx.listener(|wall, _, _, cx| wall.model.update(cx, |model, cx| model.use_lock_screen_again(None, cx))))
        });
        let taken = width + 54.0 + if help.is_some() { 176.0 } else { 0.0 };
        let row = div()
            .absolute()
            .right_0()
            .top(px(-3.0))
            .h(px(27.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .text_color(fg().opacity(0.88))
            .opacity(shown)
            .child(div().relative().w(pt(width)).h_full().children(lines.collect::<Vec<_>>()))
            .children(help)
            .child(own);
        Some((row.into_any_element(), (taken + 24.0) * f64::from(shown)))
    }
}

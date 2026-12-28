//! What several files brought: it stands in front of your pictures and is lit for a moment.

use std::time::{Duration, Instant};

use freshcoat_kit::{PictureID, Showing};
use freshcoat_model::Section;
use freshcoat_ui::{FADE, Follow, Motion, fg, look, shadow};
use freshcoat_wall::{Filter, parts::pt};
use gpui::{App, Context, Div, Global, ParentElement, Styled, Task, Window, div, px};

use crate::{page::LibraryPage, sections::Plan};

const LIT: Duration = Duration::from_millis(3200);
const GOES: Motion = Motion::Ease(1.4);
/// A page that opens later than this has nothing to do with it any more.
const FRESH: Duration = Duration::from_secs(5);

struct Announced(Vec<PictureID>, Instant);

impl Global for Announced {}

struct Begins(Instant);

impl Global for Begins {}

/// For who opens the Library because of them: a page that isn't there yet hears nothing from the model.
pub fn announce(ids: Vec<PictureID>, cx: &mut App) {
    cx.set_global(Announced(ids, Instant::now()));
}

/// The Library that is opened next begins an empty collection.
pub fn begin_collection(cx: &mut App) {
    cx.set_global(Begins(Instant::now()));
}

/// Those that came, and how brightly they are lit.
pub(crate) struct Lit {
    ids: Vec<PictureID>,
    much: Follow,
    _ends: Task<()>,
}

impl LibraryPage {
    pub(crate) fn hear_announced(&mut self, cx: &mut Context<Self>) {
        if cx.has_global::<Begins>() && cx.remove_global::<Begins>().0.elapsed() < FRESH {
            self.wall.update(cx, |wall, cx| wall.make_collection(Vec::new(), cx));
        }
        if cx.has_global::<Announced>() {
            let Announced(ids, at) = cx.remove_global::<Announced>();
            if at.elapsed() < FRESH {
                self.show_new(ids, false, cx);
            }
        }
    }

    /// The page goes where they stand. A filter that hides one of them is lifted.
    pub fn show_new(&mut self, ids: Vec<PictureID>, glides: bool, cx: &mut Context<Self>) {
        if cx.has_global::<Announced>() {
            cx.remove_global::<Announced>();
        }
        let ids: Vec<_> = ids.into_iter().filter(|id| self.model.read(cx).picture(id).is_some()).collect();
        if ids.is_empty() {
            return;
        }
        self.wall.update(cx, |wall, cx| {
            let shown = wall.shelf.items(&wall.memory.filter);
            if !ids.iter().all(|id| shown.iter().any(|item| item.picture.id == *id)) {
                wall.set_filter(Filter::default(), cx);
            }
        });
        let ends = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(LIT).await;
            this.update(cx, |own, cx| own.dim_new(GOES, cx)).ok();
        });
        let mut much = Follow::new(0.0, FADE);
        much.to(1.0);
        self.lit = Some(Lit { ids, much, _ends: ends });
        self.go(Section::Pictures, glides, cx);
    }

    fn dim_new(&mut self, motion: Motion, cx: &mut Context<Self>) {
        if let Some(lit) = &mut self.lit {
            lit.much.to_with(0.0, motion);
            cx.notify();
        }
    }

    /// At the first click somewhere.
    pub(crate) fn stop_new(&mut self, cx: &mut Context<Self>) {
        self.dim_new(FADE, cx);
    }

    #[doc(hidden)]
    pub fn lit(&self) -> &[PictureID] {
        self.lit.as_ref().map(|lit| &lit.ids[..]).unwrap_or_default()
    }

    /// The light around them, to go under the pictures in the wall's box.
    pub(crate) fn lights(&mut self, plan: &Plan, window: &Window) -> Vec<Div> {
        let Some(lit) = &mut self.lit else { return Vec::new() };
        let much = lit.much.now(window).clamp(0.0, 1.0);
        if much == 0.0 && !lit.much.is_moving() {
            self.lit = None;
            return Vec::new();
        }
        let places = lit.ids.iter().filter_map(|id| plan.hung.place(&Showing::Picture(id.clone())));
        let light = |place: freshcoat_kit::Rect| {
            let away = 4.0;
            let ring = div().absolute().inset(px(-away)).rounded(px(look::TILE_RADIUS + away)).border_2().border_color(fg().opacity(0.9));
            let glow = div().absolute().inset_0().rounded(px(look::TILE_RADIUS)).shadow(vec![glow()]);
            div().absolute().left(pt(place.x)).top(pt(place.y)).w(pt(place.width)).h(pt(place.height)).opacity(much).child(glow).child(ring)
        };
        places.map(light).collect()
    }
}

fn glow() -> gpui::BoxShadow {
    gpui::BoxShadow { color: fg().opacity(0.3), ..shadow(26.0, 0.0, 1.0).remove(0) }
}

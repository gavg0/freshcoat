use freshcoat_model::{Draft, Navigator, Route, WallpaperModel, try_on};
use freshcoat_ui::{Follow, Icon, SANS, SNAPPY, child_id, ground, icon, r};
use gpui::{
    App, Div, ElementId, Entity, FontWeight, Hsla, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div,
    prelude::FluentBuilder, px,
};

use crate::{
    ShuffleWall, WallTile,
    flow::hug,
    keep_button::{KeepButton, Kept, has_choice, keep_button},
    touch::{Plate, plate},
};

/// Everything on the page talks to these three.
#[derive(Clone)]
pub struct Around {
    pub wall: Entity<ShuffleWall>,
    pub model: Entity<WallpaperModel>,
    pub navigator: Entity<Navigator>,
}

impl Around {
    /// Changes the wall and draws the page again.
    pub fn go<T>(&self, cx: &mut App, f: impl FnOnce(&mut ShuffleWall, &mut App) -> T) -> T {
        self.wall.update(cx, |wall, cx| {
            let done = f(wall, cx);
            cx.notify();
            done
        })
    }

    pub fn studio(&self, draft: Draft, cx: &mut App) {
        self.wall.update(cx, |wall, _| wall.stays_put = true);
        self.model.update(cx, |model, cx| {
            model.draft = Some(draft);
            cx.notify();
        });
        self.navigator.update(cx, |navigator, cx| navigator.open(Route::Studio, cx));
    }
}

/// A name on a picture.
pub fn name_tag(text: SharedString) -> impl IntoElement {
    div()
        .flex()
        .flex_none()
        .items_center()
        .h(px(28.0))
        .px(px(12.0))
        .rounded_full()
        .bg(ground().opacity(0.74))
        .font_family(SANS)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(13.0))
        .line_height(px(17.0))
        .whitespace_nowrap()
        .child(text)
}

/// Keep, Studio, Try on.
#[derive(IntoElement)]
pub struct TileActions {
    around: Around,
    tile: WallTile,
    room: Option<f32>,
}

/// With a `room` they fill it, side by side.
pub fn tile_actions(around: &Around, tile: &WallTile, room: Option<f32>) -> TileActions {
    TileActions { around: around.clone(), tile: tile.clone(), room }
}

/// Icon and label, as every button has them.
pub fn labelled(symbol: Icon, label: &'static str) -> impl Fn(Hsla, f32) -> Div + 'static {
    labelled_if(symbol, label, true)
}

/// The same, and the label goes where it has no room.
pub fn labelled_if(symbol: Icon, label: &'static str, has_label: bool) -> impl Fn(Hsla, f32) -> Div + 'static {
    move |ink, _| {
        let label = has_label.then(|| div().pl(r(7.0)).child(label));
        let label = hug("label", div().flex().children(label));
        div().flex().items_center().child(icon(symbol, 16.0).text_color(ink)).child(label)
    }
}

const GAP: f32 = 8.0;
/// Icon, "Try on" or "Studio", and a little air.
const LABELLED: f32 = 87.0;

/// The first one takes what its words need, the others share the rest.
fn share(room: f32, wants: f32) -> (f32, f32) {
    let first = ((room - 2.0 * GAP) / 3.0).max(wants).floor();
    (first, ((room - 2.0 * GAP - first) / 2.0).floor())
}

impl RenderOnce for TileActions {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { around, tile, room } = self;
        let wall = around.wall.read(cx);
        let kept = wall.picture(&tile, around.model.read(cx)).cloned();
        let name = wall.library_name(&tile);
        let id = |name: &'static str| ElementId::NamedInteger(name.into(), tile.id);
        let shares = room.map(|room| {
            let model = around.model.read(cx);
            let wants = KeepButton::width(&Kept::of(kept.as_ref(), model), has_choice(model), 12.0, window);
            share(room, wants)
        });
        let is_short = shares.is_some_and(|(_, other)| other < LABELLED);
        let first = window.use_keyed_state(child_id(&id("keep"), "share"), cx, |_, _| Follow::new(shares.map_or(0.0, |to| to.0), SNAPPY));
        let widths = shares.zip(room).map(|((to, _), room)| {
            let first = first.update(cx, |first, _| {
                first.to(to);
                first.now(window)
            });
            (first, (room - 2.0 * GAP - first) / 2.0)
        });
        let own = widths.map(|(first, _)| first);
        let keep = keep_button(id("keep"), kept.as_ref(), &around.model, cx)
            .tip("Keep (return)")
            .dress(move |plate| match own {
                Some(width) => plate.main().pad(0.0).width(width),
                None => plate.main(),
            })
            .on_keep({
                let (around, tile) = (around.clone(), tile.clone());
                move |_, cx| around.go(cx, |wall, cx| wall.keep(&tile, &around.model, cx))
            });
        let other = |plate: Plate, name: &'static str| match widths {
            Some((_, width)) => plate.pad(0.0).width(width).when(is_short, |plate| plate.tip(name)),
            None => plate,
        };
        let studio = plate(id("studio"), labelled_if(Icon::Sliders, "Studio", !is_short)).on_click({
            let (around, tile, kept) = (around.clone(), tile.clone(), kept);
            move |_, cx| {
                let draft = match &kept {
                    Some(kept) => {
                        Draft { recipe: kept.recipe.clone(), name: kept.name.clone(), picture: Some(kept.id.clone()), collection: None }
                    }
                    None => {
                        let collection = around.wall.read(cx).collection.clone();
                        Draft { recipe: tile.recipe.clone(), name: name.clone(), picture: None, collection }
                    }
                };
                around.studio(draft, cx);
            }
        });
        let look = plate(id("try-on"), labelled_if(Icon::Eye, "Try on", !is_short)).on_click(move |window, cx| {
            let this = around.wall.read(cx).to_try(&tile, around.model.read(cx));
            try_on(this, &around.model, window, cx);
        });
        div().flex().gap(px(GAP)).child(keep).child(other(studio, "Studio")).child(other(look, "Try on"))
    }
}

#[cfg(test)]
mod tests {
    use super::{GAP, share};

    #[test]
    fn three_buttons_fill_the_room_whatever_the_first_one_says() {
        assert_eq!(share(316.0, 60.0), (100.0, 100.0));
        for (room, wants) in [(290.0, 142.0), (316.0, 160.0), (420.0, 164.0)] {
            let (first, other) = share(room, wants);
            assert!(first == wants && other >= 40.0 && first + 2.0 * (other + GAP) <= room);
        }
    }
}

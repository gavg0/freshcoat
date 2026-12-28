//! A picture that fills the window: its name and what to do with it.

use freshcoat_model::side;
use freshcoat_ui::{FADE, Follow, Icon, Presence, SNAPPY, button, look, poster};
use gpui::{AnyElement, App, IntoElement, ParentElement, Styled, Window, div, px};

use crate::{
    Tile, WallGrid, WallTile,
    actions::{Around, labelled, tile_actions},
    cells::drawings,
    clock::Clock,
    flow::Fading,
    paint::shade,
    touch::plate,
};

/// How long the tile takes to fill the window. After that, stepping to the next one fades instead of sending two tiles
/// across the wall.
const SETTLED: f32 = 0.6;
const BOTTOM: f32 = 32.0;
const GAP: f32 = 24.0;

struct Layer {
    tile: WallTile,
    drawn: Tile,
    seen: Follow,
}

pub struct BigLook {
    seen: Presence,
    name: Option<Fading<WallTile>>,
    open: Option<Clock>,
    is_settled: bool,
    layers: Vec<Layer>,
    /// How much the shade does for a light picture, 0 to 1.
    deeper: Follow,
}

/// From where on a picture is light, and from where on the shade does all it can.
const LIGHT: (f32, f32) = (0.4, 0.8);

fn deeper(light: f32) -> f32 {
    ((light - LIGHT.0) / (LIGHT.1 - LIGHT.0)).clamp(0.0, 1.0)
}

impl BigLook {
    pub fn new() -> Self {
        Self {
            seen: Presence::new(false, SNAPPY),
            name: None,
            open: None,
            is_settled: false,
            layers: Vec::new(),
            deeper: Follow::new(0.0, FADE),
        }
    }

    fn title_size(width: f32) -> f32 {
        if width < 1300.0 { 64.0 } else { 88.0 }
    }

    /// How high its name reaches in a window of this width.
    pub fn foot(width: f32) -> f32 {
        BOTTOM + look::BUTTON + GAP + Self::title_size(width) * freshcoat_ui::poster::HEIGHT
    }

    /// Whether its own picture covers the wall.
    pub fn covers(&mut self, is_open: bool, window: &Window) -> bool {
        if !is_open {
            (self.open, self.is_settled) = (None, false);
            self.layers.clear();
        } else if !self.is_settled {
            self.is_settled = self.open.get_or_insert_default().now(SETTLED, window) >= SETTLED;
        }
        self.is_settled
    }

    /// The picture, once it covers the wall.
    pub fn picture(&mut self, around: &Around, tile: &WallTile, height: u32, window: &Window, cx: &mut App) -> Vec<AnyElement> {
        if self.layers.last().is_none_or(|top| top.tile.id != tile.id) {
            let mut seen = Follow::new(if self.layers.is_empty() { 1.0 } else { 0.0 }, FADE);
            seen.to(1.0);
            let drawn = around.wall.update(cx, |wall, cx| wall.drawing(tile, cx));
            self.layers.push(Layer { tile: tile.clone(), drawn, seen });
        }
        let seen: Vec<f32> = self.layers.iter_mut().map(|layer| layer.seen.now(window)).collect();
        let covered = seen.iter().rposition(|seen| *seen >= 1.0).unwrap_or(0);
        self.layers.drain(..covered);
        let layers = self.layers.iter().zip(&seen[covered..]);
        layers.flat_map(|(layer, seen)| drawings(&layer.drawn, &layer.tile, height, 0.0, *seen, window)).collect()
    }

    pub fn render(
        &mut self,
        tile: Option<&WallTile>,
        grid: &WallGrid,
        around: &Around,
        window: &Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        self.seen.show(tile.is_some());
        let seen = self.seen.now(window).min(1.0);
        if let Some(tile) = tile {
            if let Some(light) = around.wall.update(cx, |wall, cx| wall.drawing(tile, cx)).borrow().light() {
                match seen > 0.0 {
                    true => self.deeper.to(deeper(light)),
                    false => self.deeper = Follow::new(deeper(light), FADE),
                }
            }
            match &mut self.name {
                Some(name) if seen > 0.0 => name.to(tile.clone()),
                name => *name = Some(Fading::new(tile.clone())),
            }
        }
        if self.seen.is_gone() {
            self.name = None;
        }
        let name = self.name.as_mut()?;
        let at = name.at(window);
        let (width, side) = (f32::from(grid.size.width), side(window));
        let size = Self::title_size(width);
        let title = |tile: &WallTile, seen: f32| div().opacity(seen).child(poster(tile.name.clone(), size, 118.0).fit(width - 2.0 * side));
        let before = name.before.as_ref().map(|before| title(before, 1.0 - at).absolute().top_0().left_0());
        let tile = name.now.clone();
        let step = |id: &'static str, symbol: Icon, by: isize, about: &'static str| {
            let around = around.clone();
            button(id, about).icon(symbol).icon_only().on_click(move |_, _, cx| around.go(cx, |wall, _| wall.step(by)))
        };
        let more = plate("more", labelled(Icon::Grid, "More like this")).on_click({
            let (around, tile) = (around.clone(), tile.clone());
            move |_, cx| around.go(cx, |wall, _| wall.more_like(&tile))
        });
        let back = button("back-to-wall", "Back to the wall").key("esc").on_click({
            let around = around.clone();
            move |_, _, cx| around.go(cx, |wall, _| wall.close())
        });
        let deeper = self.deeper.now(window);
        let row = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(tile_actions(around, &tile, None))
            .child(more)
            .child(div().flex_1().min_w(px(16.0)))
            .child(div().flex().gap(px(2.0)).child(step("before", Icon::ChevronLeft, -1, "Picture before (←)")).child(step(
                "next",
                Icon::ChevronRight,
                1,
                "Next picture (→)",
            )))
            .child(back);
        let own = div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .opacity(seen)
            .child(div().absolute().inset_0().child(shade(false, 0.78 + 0.18 * deeper, 0.0)))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(GAP))
                    .px(px(side))
                    .pb(px(BOTTOM))
                    .pt(px(170.0 + 130.0 * deeper))
                    .child(div().relative().child(title(&tile, at)).children(before))
                    .child(row),
            );
        Some(own.into_any_element())
    }
}

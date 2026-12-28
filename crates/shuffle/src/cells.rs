//! The twelve places of the wall. Pointed at, a picture grows over its neighbours; opened, it fills the window.

use freshcoat_ui::{FADE, Follow, Icon, Motion, SNAPPY, fg, ground, icon, play_sign, sans};
use gpui::{AnyElement, App, Bounds, IntoElement, ParentElement, Pixels, Styled, Window, div, point, prelude::FluentBuilder, px};

use crate::{
    Tile, WallGrid, WallPainter, WallTile,
    actions::{Around, name_tag, tile_actions},
    clock::{Clock, Late, eased},
    dock::REACH,
    paint::{colors, shade, sheet},
};

const RADIUS: f32 = 20.0;
const COMES: f32 = 0.3;
/// On its way back it must not swing: smaller than its place it would leave a hole in the wall and cut its buttons.
const BACK: Motion = Motion::Spring { response: 0.4, damping: 1.0 };

/// One picture in a place, while the next one comes in over it.
struct Layer {
    tile: WallTile,
    drawn: Tile,
    clock: Clock,
}

pub struct Cell {
    index: usize,
    rect: [Follow; 4],
    grown: Follow,
    layers: Vec<Layer>,
    actions: Late,
    /// The last tile it was pointed at with: its buttons are still there while they fade.
    acted: Option<WallTile>,
    marks: Follow,
    check: Follow,
}

/// What the wall wants of a place right now.
#[derive(Clone)]
pub struct Wants {
    pub tile: Option<WallTile>,
    pub is_pointed: bool,
    pub is_open: bool,
    /// The rows are there at once: another window size, or a picture that covers all of it.
    pub jumps: bool,
}

/// How many pixels high a picture of this shape is that covers `room`.
pub fn pixels(room: Bounds<Pixels>, aspect: f32, scale: f32) -> f32 {
    f32::from(room.size.height).max(f32::from(room.size.width) / aspect) * scale
}

/// The pictures of a tile, and its colours below them while they aren't there. `seen` fades all of it.
pub fn drawings(drawn: &Tile, tile: &WallTile, height: u32, radius: f32, seen: f32, window: &Window) -> Vec<AnyElement> {
    let mut drawn = drawn.borrow_mut();
    let shown = drawn.shown(height, window);
    let is_covered = shown.iter().any(|(_, shown)| *shown >= 1.0);
    let below = (!is_covered).then(|| colors(&tile.recipe, radius).map(|el| el.opacity(seen).into_any_element()));
    let problem = drawn.problem().map(|problem| {
        div()
            .absolute()
            .inset_0()
            .p(px(16.0))
            .flex()
            .items_center()
            .justify_center()
            .opacity(seen)
            .child(sans(13.0).p(px(12.0)).rounded(px(10.0)).bg(ground().opacity(0.74)).text_center().child(problem.clone()))
            .into_any_element()
    });
    let sheets = shown.into_iter().map(|(image, shown)| sheet(image, shown * seen, radius));
    below.into_iter().flatten().chain(sheets).chain(problem).collect()
}

impl Cell {
    pub fn new(index: usize) -> Self {
        Self {
            index,
            rect: [Follow::new(0.0, SNAPPY); 4],
            grown: Follow::new(0.0, SNAPPY),
            layers: Vec::new(),
            actions: Late::new(),
            acted: None,
            marks: Follow::new(1.0, FADE),
            check: Follow::new(0.0, FADE),
        }
    }

    /// Whether it is still on its way back to its place.
    pub fn is_settling(&self) -> bool {
        self.rect.iter().any(Follow::is_moving)
    }

    /// How far above its neighbours it lies.
    pub fn level(&self, wants: &Wants) -> u8 {
        match () {
            _ if wants.is_pointed && wants.is_open => 3,
            _ if wants.is_pointed => 2,
            _ if self.is_settling() => 1,
            _ => 0,
        }
    }

    pub fn target(&self, grid: &WallGrid, wants: &Wants) -> Bounds<Pixels> {
        match (wants.is_pointed, wants.is_open) {
            (true, true) => grid.window(),
            (true, false) => grid.grown(self.index),
            _ => grid.cell(self.index),
        }
    }

    fn put(&mut self, tile: Option<&WallTile>, around: &Around, cx: &mut App) {
        let Some(tile) = tile else { return self.layers.clear() };
        match self.layers.last_mut().filter(|top| top.tile.id == tile.id) {
            // Another crop of the same photo.
            Some(top) => top.tile.clone_from(tile),
            None => {
                let drawn = around.wall.update(cx, |wall, cx| wall.drawing(tile, cx));
                self.layers.push(Layer { tile: tile.clone(), drawn, clock: Clock::default() });
                let extra = self.layers.len().saturating_sub(3);
                self.layers.drain(..extra);
            }
        }
    }

    pub fn render(&mut self, grid: &WallGrid, wants: Wants, around: &Around, window: &mut Window, cx: &mut App) -> AnyElement {
        self.put(wants.tile.as_ref(), around, cx);
        let target = self.target(grid, &wants);
        let way = [target.left(), target.top(), target.size.width, target.size.height].map(f32::from);
        let motion = if way[2] > self.rect[2].now(window) { SNAPPY } else { BACK };
        for (side, to) in self.rect.iter_mut().zip(way) {
            if wants.jumps { side.snap(to) } else { side.to_with(to, motion) }
        }
        let is_grown = wants.is_pointed && !wants.is_open;
        self.grown.to(f32::from(is_grown));
        let [x, y, width, height] = self.rect.each_mut().map(|side| side.now(window));
        let scale = window.scale_factor();
        let whole = |at: f32| px((at * scale).round() / scale);
        let place = Bounds::from_corners(point(whole(x), whole(y)), point(whole(x + width), whole(y + height)));
        let grown = self.grown.now(window).clamp(0.0, 1.0);
        let radius = RADIUS * grown;

        let is_kept = wants.tile.as_ref().is_some_and(|tile| around.wall.read(cx).picture(tile, around.model.read(cx)).is_some());
        self.check.to(f32::from(is_kept));
        self.marks.to(f32::from(!wants.is_pointed));
        let (check, marks) = (self.check.now(window), self.marks.now(window));
        let needs = WallPainter::height(pixels(target, grid.aspect, scale));
        let delay = self.index as f32 * 0.03;
        let mut pictures = Vec::with_capacity(self.layers.len());
        let mut covered = 0;
        for (i, layer) in self.layers.iter_mut().enumerate() {
            let there = eased(layer.clock.now(delay + COMES, window), delay, COMES);
            if there >= 1.0 {
                covered = i;
            }
            let inner = drawings(&layer.drawn, &layer.tile, needs, radius, there, window);
            pictures.push(div().absolute().left_0().top(px(16.0 * (1.0 - there))).size_full().children(inner));
        }
        self.layers.drain(..covered);
        pictures.drain(..covered);

        let below = if wants.is_pointed || grown > 0.0 {
            let grown = grid.grown(self.index);
            (f32::from(grown.bottom()) - (f32::from(grid.size.height) - REACH)).max(0.0)
        } else {
            0.0
        };
        if is_grown {
            self.acted.clone_from(&wants.tile);
        }
        let actions = self.actions.now(is_grown, window);
        let acted = self.acted.clone().filter(|_| actions > 0.0).map(|tile| {
            div()
                .absolute()
                .left_0()
                .bottom_0()
                .w(grid.grown(self.index).size.width)
                .p(px(17.0))
                .pb(px(17.0 + below))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .opacity(actions)
                .child(div().flex().child(name_tag(tile.name.clone())))
                .child(tile_actions(around, &tile, Some(f32::from(grid.grown(self.index).size.width) - 34.0)))
        });

        let in_last_row = self.index >= WallGrid::COUNT - WallGrid::COLUMNS;
        let wall = around.wall.read(cx);
        let name = wants.tile.as_ref().filter(|_| wall.photo.is_some() && wall.like.is_none() && self.index == 0);
        // Of a video the crops keep moving. Everything else is a drawing of its first frame.
        let moves = wants.tile.as_ref().filter(|tile| tile.recipe.is_plain_photo());
        let seconds = moves.and_then(|tile| around.model.read(cx).video_seconds(&tile.recipe));
        let signs = (marks > 0.0 && (check > 0.0 || name.is_some() || seconds.is_some())).then(|| {
            div()
                .absolute()
                .left(px(12.0))
                .bottom(px(if in_last_row { 12.0 + REACH - 2.0 } else { 12.0 }))
                .flex()
                .items_center()
                .gap(px(8.0))
                .opacity(marks)
                .when(check > 0.0, |el| el.child(checked(check)))
                .children(name.map(|tile| name_tag(tile.name.clone())))
                .children(seconds.map(play_sign))
        });

        div()
            .absolute()
            .left(place.left())
            .top(place.top())
            .w(place.size.width)
            .h(place.size.height)
            .overflow_hidden()
            .children(pictures)
            .when(grown > 0.0, |el| {
                let dark = div().absolute().left_0().right_0().bottom_0().h(px(150.0 + below)).opacity(grown);
                el.child(dark.child(shade(false, 0.6, radius)))
            })
            .children(signs)
            .children(acted)
            .when(grown > 0.0, |el| {
                el.child(div().absolute().inset_0().rounded(px(radius)).border(px(3.0)).border_color(fg()).opacity(grown))
            })
            .into_any_element()
    }
}

fn checked(seen: f32) -> impl IntoElement {
    let mark = div().size(px(28.0)).rounded_full().bg(fg()).flex().items_center().justify_center();
    div()
        .flex_none()
        .size(px(28.0))
        .relative()
        .opacity(seen)
        .child(div().absolute().inset(px(-1.0)).rounded_full().border_1().border_color(ground().opacity(0.4)))
        .child(mark.child(icon(Icon::Checkmark, 15.0).text_color(ground())))
}

//! A page grows out of the picture it was opened from, and goes back into it.

use freshcoat_kit::{Rect, Showing};
use freshcoat_model::{Detail, Origin, Route, WallpaperModel, picture};
use freshcoat_ui::{
    FADE, Follow, SNAPPY,
    motion::{lerp, smoothstep},
};
use gpui::{Div, Entity, ParentElement, Pixels, Size, Styled, Window, div, px};

/// Where a page came from, for as long as it is open.
#[derive(Clone)]
pub struct From {
    pub origin: Origin,
    /// The page with that picture.
    pub page: u64,
    /// The window as it was then. In another one the picture is somewhere else.
    room: Size<Pixels>,
    /// What is on hangs first.
    was_on: bool,
}

fn is_on(route: &Route, model: &WallpaperModel) -> bool {
    matches!(route, Route::Collection(id) if model.is_showing(&Showing::Collection(id.clone())))
}

impl From {
    pub fn new(origin: Origin, page: u64, route: &Route, model: &WallpaperModel, window: &Window) -> Self {
        Self { origin, page, room: window.viewport_size(), was_on: is_on(route, model) }
    }

    /// Whether the page can go back there. `route` is its own.
    pub fn is_there(&self, route: &Route, model: &WallpaperModel, window: &Window) -> bool {
        let is_gone = matches!(route, Route::Collection(id) if model.collection(id).is_none());
        self.room == window.viewport_size() && !is_gone && self.was_on == is_on(route, model)
    }
}

/// A page between a picture and the whole window.
pub struct Flight {
    origin: Origin,
    /// 0 is the picture, 1 the page.
    way: Follow,
    /// The page itself, once its own picture is there.
    page: Follow,
}

impl Flight {
    pub fn up(origin: Origin) -> Self {
        let mut way = Follow::new(0.0, SNAPPY);
        way.to(1.0);
        Self { origin, way, page: Follow::new(0.0, FADE) }
    }

    /// Back from wherever it is. The collection may show another picture by now.
    pub fn down(from: &From, before: Option<Self>, route: &Route, model: &WallpaperModel) -> Self {
        let (mut way, page) = before.map_or_else(|| (Follow::new(1.0, SNAPPY), Follow::new(1.0, FADE)), |before| (before.way, before.page));
        way.to(0.0);
        let mut origin = from.origin.clone();
        if let Route::Collection(id) = route
            && let Some(now) = model.collection(id).and_then(|one| model.recipe(&model.slot_now(one)?))
        {
            origin.recipe = now;
        }
        Self { origin, way, page }
    }

    /// How much of the page is there.
    pub fn step(&mut self, has_picture: bool, window: &Window) -> f32 {
        let way = self.way.now(window);
        if self.way.target() == 1.0 && (has_picture || !self.way.is_moving()) {
            self.page.to(1.0);
        }
        self.page.now(window) * smoothstep(0.5, 0.94, way)
    }

    pub fn has_landed(&self) -> bool {
        self.way.target() == 0.0 && self.way.at() <= 0.01
    }

    fn place(&self, room: Size<Pixels>) -> (Rect, f32) {
        let (at, from) = (self.way.at().max(0.0), self.origin.place);
        let between = |from: f64, to: f32| from + (f64::from(to) - from) * f64::from(at);
        let (x, y) = (between(from.x, 0.0), between(from.y, 0.0));
        let place = Rect::new(x, y, between(from.width, room.width.into()).max(1.0), between(from.height, room.height.into()).max(1.0));
        (place, lerp(self.origin.radius, 0.0, at).max(0.0))
    }

    /// The picture under the page.
    pub fn picture(&self, model: &Entity<WallpaperModel>, window: &Window) -> Div {
        let (place, radius) = self.place(window.viewport_size());
        let drawn = |id: &'static str| picture(id, model, Some(self.origin.recipe.clone()), Detail::Window).once().now();
        // The words on a tile don't vanish at once.
        let shown = smoothstep(0.0, 0.16, self.way.at());
        let side = |points: f64| px(points as f32);
        let picture = div().absolute().left(side(place.x)).top(side(place.y)).w(side(place.width)).h(side(place.height));
        div()
            .absolute()
            .inset_0()
            // The drawing for the whole window begins with the click.
            .child(div().absolute().inset_0().opacity(0.0).child(drawn("ahead")))
            .child(picture.opacity(shown).child(drawn("flight").radius(radius)))
    }
}

#[cfg(test)]
mod tests {
    use freshcoat_kit::{Palette, Recipe, ShapeKind};
    use gpui::size;

    use super::*;

    #[test]
    fn it_begins_at_its_picture_and_ends_as_the_window() {
        let recipe = Recipe::shaped(ShapeKind::Sheets, [], Palette::COBALT.colors);
        let origin = Origin { place: Rect::new(36.0, 700.0, 540.0, 260.0), radius: 14.0, recipe };
        let room = size(px(1440.0), px(900.0));
        let mut flight = Flight::up(origin.clone());
        assert_eq!(flight.place(room), (origin.place, 14.0));
        flight.way.snap(1.0);
        assert_eq!(flight.place(room), (Rect::new(0.0, 0.0, 1440.0, 900.0), 0.0));
        flight.way.snap(-0.1);
        assert_eq!(flight.place(room), (origin.place, 14.0), "a spring's swing doesn't make it smaller than its tile");
    }
}

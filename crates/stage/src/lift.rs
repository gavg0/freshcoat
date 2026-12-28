//! The picture that follows the hand, and then flies to where it was let go.

use std::sync::Arc;

use freshcoat_kit::{PictureID, Recipe};
use freshcoat_model::{Detail, picture};
use freshcoat_ui::{FADE, Follow, Motion, SNAPPY, fg, ground, picture_edge, sans, shadow, text};
use gpui::{
    AnyElement, Bounds, Corners, IntoElement, ParentElement, Pixels, Point, RenderImage, Styled, Window, canvas, div,
    prelude::FluentBuilder, px,
};

use crate::{
    hand::Place,
    page::{Scene, StagePage},
    pile::Pile,
};

const CLOSE: Motion = Motion::Spring { response: 0.3, damping: 0.86 };

#[derive(Clone)]
pub(crate) enum Face {
    Recipe(Box<Recipe>),
    Image(Arc<RenderImage>),
    Empty,
}

pub(crate) enum Goal {
    Hand,
    /// Its place in the timeline, that may still move.
    Slot(PictureID),
    Back(Place),
    Away,
}

/// The picture that follows the hand, and then flies to where it was let go.
pub(crate) struct Lift {
    face: Face,
    pub goal: Goal,
    /// The others that are held with it.
    pub pile: Pile,
    /// Where in the picture the hand is, in shares.
    grab: [f32; 2],
    place: [Follow; 4],
    shown: Follow,
    size: Follow,
    /// How far it is lifted off the page.
    up: Follow,
    /// The word that it would be taken out.
    out: Follow,
}

impl Lift {
    /// Out of `place`, by the point the hand is at.
    pub fn new(face: Face, pile: Pile, place: Place, at: Point<Pixels>) -> Self {
        let [left, top, wide, high] = place;
        let share = |at: f32, from: f32, size: f32| ((at - from) / size.max(1.0)).clamp(0.0, 1.0);
        let mut up = Follow::new(0.0, FADE);
        up.to(1.0);
        Self {
            face,
            goal: Goal::Hand,
            pile,
            grab: [share(f32::from(at.x), left, wide), share(f32::from(at.y), top, high)],
            place: place.map(|at| Follow::new(at, SNAPPY)),
            shown: Follow::new(1.0, FADE),
            size: Follow::new(1.0, FADE),
            up,
            out: Follow::new(0.0, FADE),
        }
    }

    /// The tile that isn't drawn in the row, because it is still on its way.
    pub fn landing(&self) -> Option<&PictureID> {
        if let Goal::Slot(id) = &self.goal { Some(id) } else { None }
    }

    pub fn go(&mut self, goal: Goal) {
        let is_gone = matches!(goal, Goal::Away);
        self.shown.to(if is_gone { 0.0 } else { 1.0 });
        self.size.to(if is_gone { 0.86 } else { 1.0 });
        self.up.to(0.0);
        self.goal = goal;
    }
}

impl StagePage {
    pub(crate) fn draw_lift(
        &mut self,
        scene: &Scene,
        slot: Option<Option<Place>>,
        hand: Option<Point<Pixels>>,
        is_out: bool,
        window: &mut Window,
    ) -> Option<AnyElement> {
        let model = self.model.clone();
        let is_light = self.drop_light.is_some();
        let lift = self.lift.as_mut()?;
        lift.out.to(f32::from(is_out && matches!(lift.goal, Goal::Hand)));
        match (&lift.goal, hand) {
            (Goal::Hand, Some(at)) => {
                let high = if is_light { scene.frame.track() * 0.6 } else { scene.frame.tile };
                // A light shows it already.
                lift.shown.to(if is_light { 0.72 } else { 1.0 });
                lift.place[2].to(high * 1.55);
                lift.place[3].to(high);
                let size = [lift.place[2].now(window), lift.place[3].now(window)];
                lift.place[0].snap(f32::from(at.x) - lift.grab[0] * size[0]);
                lift.place[1].snap(f32::from(at.y) - lift.grab[1] * size[1]);
            }
            (Goal::Slot(_), _) => {
                let to = slot.flatten();
                lift.place.iter_mut().zip(to.into_iter().flatten()).for_each(|(at, to)| at.to_with(to, CLOSE));
            }
            (Goal::Back(to), _) => lift.place.iter_mut().zip(to).for_each(|(at, to)| at.to_with(*to, CLOSE)),
            (Goal::Away, _) | (Goal::Hand, None) => {}
        }
        let [left, top, wide, high] = lift.place.each_mut().map(|at| at.now(window));
        let (shown, out, size) = (lift.shown.now(window), lift.out.now(window), lift.size.now(window));
        let (left, top) = (left + wide * (1.0 - size) / 2.0, top + high * (1.0 - size) / 2.0);
        let (wide, high) = (wide * size, high * size);
        let is_there = !lift.place.iter().any(Follow::is_moving) && !lift.shown.is_moving();
        if is_there && !matches!(lift.goal, Goal::Hand) {
            lift.pile.put_away(window);
            self.lift = None;
            window.request_animation_frame();
            return None;
        }
        let radius = 9.0;
        let face = match &lift.face {
            Face::Recipe(recipe) => {
                picture("lifted", &model, (**recipe).clone(), Detail::Small).radius(radius).fade(false).into_any_element()
            }
            Face::Image(image) => cover(image.clone(), radius).into_any_element(),
            Face::Empty => div().into_any_element(),
        };
        let up = lift.up.now(window);
        let under = div().absolute().inset_0().rounded(px(radius)).shadow(shadow(30.0, 14.0, 0.8 * up));
        let words = sans(text::LABEL).absolute().left(px(-60.0)).right(px(-60.0)).top(px(high + 12.0)).flex().justify_center().child(
            div()
                .px(px(12.0))
                .py(px(7.0))
                .rounded(px(10.0))
                .whitespace_nowrap()
                .bg(ground().opacity(0.86))
                .border_1()
                .border_color(fg().opacity(0.14))
                .child(if lift.pile.count > 1 { "Let go to take them out" } else { "Let go to take it out" }),
        );
        let el = div()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(wide.max(1.0)))
            .h(px(high.max(1.0)))
            .opacity(shown.clamp(0.0, 1.0))
            .children(lift.pile.under(wide, high, up, window))
            .child(div().size_full().relative().child(under).child(face).child(picture_edge(radius, up)))
            .children(lift.pile.badge(up))
            .when(out > 0.0, |el| el.child(words.opacity(out)));
        Some(el.into_any_element())
    }
}

/// An image that covers its place.
pub(crate) fn cover(image: Arc<RenderImage>, radius: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |room, (), window, _| {
            let size = image.size(0);
            let aspect = size.width.0 as f32 / size.height.0.max(1) as f32;
            let (wide, high) = (f32::from(room.size.width), f32::from(room.size.height));
            let high = high.max(wide / aspect);
            let full = gpui::size(px(high * aspect), px(high));
            let whole = Bounds::new(room.center() - gpui::point(full.width / 2.0, full.height / 2.0), full);
            let corners = Corners::all(px(radius)).clamp_radii_for_quad_size(room.size);
            window.paint_image(room, whole, corners, image.clone(), 0, false).ok();
        },
    )
    .size_full()
}

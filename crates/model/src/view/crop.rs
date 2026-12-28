use std::{rc::Rc, sync::Arc};

use freshcoat_kit::{DisplayInfo, PhotoBase, RGB, Rect};
use freshcoat_render::{PhotoFile, PhotoSource};
use freshcoat_ui::{FADE, fg, ground, look, picture_edge};
use gpui::{
    App, Bounds, Context, ElementId, Entity, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, Point, RenderOnce, Styled, Task, Window, canvas, div, point, prelude::FluentBuilder, px, size,
};

use super::{
    images::{Fit, Layers},
    paint::photo_colors,
    sheet::{Sheet, begins},
};
use crate::WallpaperModel;

/// A whole photo, uncropped and small.
#[derive(Clone)]
pub struct PhotoPeek {
    image: Arc<Sheet>,
    pub width: usize,
    pub height: usize,
    /// Pictures inside a dynamic wallpaper; 1 for an ordinary photo.
    pub count: usize,
    /// The five that stand for it, dark to light.
    pub colors: [RGB; 5],
}

impl PartialEq for PhotoPeek {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.image, &other.image)
    }
}

impl PhotoPeek {
    pub fn aspect(&self) -> f32 {
        self.width as f32 / self.height.max(1) as f32
    }

    /// Reads it on another thread. None when the photo isn't there or can't be read. `longest` is in pixels: 1100 for a
    /// large frame, 640 in a panel.
    pub fn load<T: 'static>(model: &Entity<WallpaperModel>, photo: &PhotoBase, longest: usize, cx: &mut Context<T>) -> Task<Option<Self>> {
        let (shelf, photo) = (model.read(cx).cache().shelf.clone(), photo.clone());
        cx.background_executor().spawn(async move {
            let file = shelf.file(&photo.source)?;
            let count = PhotoFile::info(&file)?.frames.max(1);
            let frame = photo.frame.clamp(0, count as i64 - 1);
            let drawn = PhotoFile::load(&file, frame, longest).ok()?.drawn().ok()?;
            Some(Self { image: Sheet::new(&drawn)?, width: drawn.width, height: drawn.height, count, colors: photo_colors(&drawn) })
        })
    }
}

/// A part of a photo, in shares of it, over the whole place it is put in.
pub fn photo_part(peek: &PhotoPeek, part: Rect, radius: f32) -> impl IntoElement + use<> {
    let (image, fit) = (peek.image.clone(), Fit { radius, part, waits: 0.0 });
    canvas(|_, window, _| begins(window), move |room, (), window, _| fit.paint(room, &image, false, window)).size_full()
}

type OnMove = Rc<dyn Fn(f32, f32, &mut Window, &mut App)>;
type OnDone = Rc<dyn Fn(&mut Window, &mut App)>;

/// The whole photo with the part every display shows. Drag the frame, or press beside it to bring it there.
#[derive(IntoElement)]
pub struct CropFrame {
    id: ElementId,
    model: Entity<WallpaperModel>,
    photo: PhotoBase,
    peek: Option<PhotoPeek>,
    display: DisplayInfo,
    room: (f32, f32),
    on_move: Option<OnMove>,
    on_done: Option<OnDone>,
}

/// `display` is the one whose part is clear; the others are dashed. As large as it gets within `room`, in the photo's
/// shape. While `peek` is still None it is an empty place that the photo fades into.
pub fn crop_frame(
    id: impl Into<ElementId>,
    model: &Entity<WallpaperModel>,
    photo: &PhotoBase,
    peek: Option<&PhotoPeek>,
    display: &DisplayInfo,
    room: (f32, f32),
) -> CropFrame {
    CropFrame {
        id: id.into(),
        model: model.clone(),
        photo: photo.clone(),
        peek: peek.cloned(),
        display: display.clone(),
        room,
        on_move: None,
        on_done: None,
    }
}

impl CropFrame {
    /// Where the focus goes, in shares of the photo and always inside what the zoom allows.
    pub fn on_move(mut self, f: impl Fn(f32, f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_move = Some(Rc::new(f));
        self
    }

    /// The mouse let go.
    pub fn on_done(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_done = Some(Rc::new(f));
        self
    }

    /// As large as it is drawn: the photo's shape within the room.
    pub fn size(aspect: f32, (width, height): (f32, f32)) -> (f32, f32) {
        let width = width.min(height * aspect);
        (width.round(), (width / aspect).round())
    }
}

struct State {
    layers: Layers,
    bounds: Bounds<Pixels>,
    /// The press, and where the focus was then.
    grip: Option<(Point<Pixels>, (f32, f32))>,
}

/// The nearest focus the zoom allows.
fn held(at: f32, part: f64) -> f32 {
    let half = part as f32 / 2.0;
    at.min(1.0 - half).max(half)
}

impl RenderOnce for CropFrame {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, model, photo, peek, display, room, on_move, on_done } = self;
        let state = window.use_keyed_state(ElementId::NamedChild(Arc::new(id.clone()), "crop".into()), cx, |_, _| State {
            layers: Layers::new(FADE),
            bounds: Bounds::default(),
            grip: None,
        });
        let shown = state.update(cx, |state, _| {
            match &peek {
                Some(peek) => state.layers.put(peek.image.clone(), true),
                None => state.layers.clear(),
            }
            state.layers.shown(window)
        });
        let aspect = peek.as_ref().map_or(1.6, PhotoPeek::aspect);
        let (width, height) = Self::size(aspect, room);
        let part_of = move |display: &DisplayInfo| photo.crop(aspect, display.size.aspect() as f32);
        let main = part_of(&display);
        let place = move |part: Rect| {
            Bounds::new(
                point(px(part.x as f32 * width), px(part.y as f32 * height)),
                size(px(part.width as f32 * width), px(part.height as f32 * height)),
            )
        };
        let frame = |part: Rect| {
            let at = place(part);
            div().absolute().left(at.left()).top(at.top()).w(at.size.width).h(at.size.height).rounded(px(5.0))
        };
        let others: Vec<_> = model.read(cx).displays().iter().filter(|other| other.id != display.id).map(&part_of).collect();
        let layers = shown.into_iter().map(|(image, there)| {
            let paint = canvas(
                |_, window, _| begins(window),
                move |room, (), window, _| {
                    let whole = Fit { radius: look::STRIP_RADIUS, ..Fit::default() };
                    whole.paint(room, &image, false, window);
                    let shade = gpui::fill(room, ground().opacity(0.54)).corner_radii(px(look::STRIP_RADIUS));
                    window.paint_quad(shade);
                    let clear = place(main);
                    let clear = Bounds::new(room.origin + clear.origin, clear.size);
                    let Some(image) = image.painted(true, window) else { return };
                    window.paint_image(clear, room, px(5.0).into(), image, 0, false).ok();
                },
            );
            div().absolute().inset_0().opacity(there).child(paint.size_full())
        });
        let middle = place(main).center();
        let marks = div()
            .absolute()
            .inset_0()
            .children(others.into_iter().map(|part| frame(part).border_1().border_dashed().border_color(fg().opacity(0.55))))
            .child(frame(main).border_2().border_color(fg()))
            .child(
                div()
                    .absolute()
                    .left(middle.x - px(10.0))
                    .top(middle.y - px(10.0))
                    .size(px(20.0))
                    .rounded_full()
                    .border(px(2.5))
                    .border_color(fg())
                    .bg(ground().opacity(0.35)),
            );
        let follow = Rc::new({
            let (state, on_move) = (state.clone(), on_move);
            move |at: Point<Pixels>, window: &mut Window, cx: &mut App| {
                let own = state.read(cx);
                let (Some((press, from)), Some(on_move)) = (own.grip, &on_move) else { return };
                let (width, height) = (f32::from(own.bounds.size.width).max(1.0), f32::from(own.bounds.size.height).max(1.0));
                let x = from.0 + f32::from(at.x - press.x) / width;
                let y = from.1 + f32::from(at.y - press.y) / height;
                on_move(held(x, main.width), held(y, main.height), window, cx);
            }
        });
        let press = {
            let (state, follow) = (state.clone(), follow.clone());
            move |event: &MouseDownEvent, window: &mut Window, cx: &mut App| {
                state.update(cx, |own, _| {
                    let at = event.position - own.bounds.origin;
                    let at = (f32::from(at.x) / width, f32::from(at.y) / height);
                    let is_inside = (main.x..main.x + main.width).contains(&f64::from(at.0))
                        && (main.y..main.y + main.height).contains(&f64::from(at.1));
                    let from = if is_inside { (main.mid_x() as f32, main.mid_y() as f32) } else { at };
                    own.grip = Some((event.position, from));
                });
                follow(event.position, window, cx);
                cx.stop_propagation();
            }
        };
        // The mouse may leave the photo while it drags, so the window tells about it.
        let watch = {
            let state = state.clone();
            canvas(
                {
                    let state = state.clone();
                    move |bounds, _, cx| state.update(cx, |own, _| own.bounds = bounds)
                },
                move |_, (), window, _| {
                    let (on_state, moved) = (state.clone(), follow);
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                        if phase.bubble() && on_state.read(cx).grip.is_some() {
                            moved(event.position, window, cx);
                        }
                    });
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                        if phase.bubble()
                            && event.button == MouseButton::Left
                            && state.update(cx, |own, _| own.grip.take()).is_some()
                            && let Some(done) = &on_done
                        {
                            done(window, cx);
                        }
                    });
                },
            )
            .absolute()
            .inset_0()
        };
        div()
            .id(id)
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(height))
            .rounded(px(look::STRIP_RADIUS))
            .bg(freshcoat_ui::theme::panel())
            .children(layers)
            .when(peek.is_some(), |el| el.child(marks).child(watch).on_mouse_down(MouseButton::Left, press))
            .child(picture_edge(look::STRIP_RADIUS, 0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frame_stays_inside_the_photo() {
        assert_eq!(held(0.0, 0.5), 0.25);
        assert_eq!(held(0.9, 0.5), 0.75);
        assert_eq!(held(0.4, 0.5), 0.4);
        assert_eq!(held(0.1, 1.0), 0.5);
    }

    #[test]
    fn a_tall_photo_keeps_within_its_room() {
        assert_eq!(CropFrame::size(0.5, (440.0, 260.0)), (130.0, 260.0));
        assert_eq!(CropFrame::size(2.0, (440.0, 300.0)), (440.0, 220.0));
    }
}

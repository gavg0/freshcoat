use std::sync::Arc;

use freshcoat_render::Drawn;
use freshcoat_ui::{Follow, Motion};
use gpui::{Bounds, ParentElement, Pixels, RenderImage, Styled, Window, canvas, div, point, px, size};
use image::{Frame, RgbaImage};

/// Images over each other: a jump fades in over the ones before, a step of a drag takes the place of the last.
pub struct Sheets {
    stack: Vec<(Arc<RenderImage>, Follow)>,
    motion: Motion,
}

/// Copies the pixels: a whole window belongs on another thread.
pub fn image(drawn: &Drawn) -> Option<Arc<RenderImage>> {
    let pixels = RgbaImage::from_raw(drawn.width as u32, drawn.height as u32, drawn.bgra.to_vec())?;
    Some(Arc::new(RenderImage::new([Frame::new(pixels)])))
}

impl Sheets {
    const MOST: usize = 4;

    pub fn new(motion: Motion) -> Self {
        Self { stack: Vec::new(), motion }
    }

    pub fn is_empty(&self) -> bool {
        self.stack.is_empty()
    }

    pub fn put(&mut self, image: Arc<RenderImage>, fades: bool) {
        match self.stack.last_mut() {
            Some(top) if !fades => top.0 = image,
            None if !fades => self.stack.push((image, Follow::new(1.0, self.motion))),
            _ => {
                let mut shown = Follow::new(0.0, self.motion);
                shown.to(1.0);
                self.stack.push((image, shown));
                let extra = self.stack.len().saturating_sub(Self::MOST);
                self.stack.drain(..extra);
            }
        }
    }

    /// Each covers the place it is put in, cut to its corners.
    pub fn elements(&mut self, radius: f32, window: &Window) -> impl Iterator<Item = gpui::Div> + use<> {
        let shown: Vec<f32> = self.stack.iter_mut().map(|(_, shown)| shown.now(window)).collect();
        let covered = shown.iter().rposition(|shown| *shown >= 1.0).unwrap_or(0);
        self.stack.drain(..covered);
        let sheets: Vec<_> = self.stack.iter().map(|(image, _)| image.clone()).zip(shown.into_iter().skip(covered)).collect();
        sheets.into_iter().map(move |(image, shown)| {
            let paint = canvas(|_, _, _| (), move |room, (), window, _| cover(room, &image, radius, window));
            div().absolute().inset_0().opacity(shown).child(paint.size_full())
        })
    }
}

fn cover(room: Bounds<Pixels>, image: &Arc<RenderImage>, radius: f32, window: &mut Window) {
    let drawn = image.size(0);
    let aspect = drawn.width.0 as f32 / drawn.height.0.max(1) as f32;
    let (width, height) = (f32::from(room.size.width), f32::from(room.size.height));
    let high = height.max(width / aspect);
    let whole = size(px(high * aspect), px(high));
    let at = room.center() - point(whole.width / 2.0, whole.height / 2.0);
    window.paint_image(room, Bounds::new(at, whole), px(radius).into(), image.clone(), 0, false).ok();
}

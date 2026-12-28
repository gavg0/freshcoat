use std::sync::Arc;

use freshcoat_kit::{PixelSize, Recipe};
use freshcoat_render::{Cancel, Drawn};
use freshcoat_ui::{Motion, theme::ground};
use gpui::{App, Context, ElementId, Entity, Global, IntoElement, ParentElement, RenderOnce, Rgba, Styled, Task, Window, div};

use super::{
    images::{Fit, Layers},
    sheet::Sheet,
};
use crate::WallpaperModel;

/// The room a page stands in: the picture that is on, out of focus and dimmed until words are easy to read on it.
#[derive(IntoElement)]
pub struct Wash {
    id: ElementId,
    model: Entity<WallpaperModel>,
    recipe: Option<Recipe>,
    light: f32,
}

impl Wash {
    /// Fills what it is put in. Another recipe fades over.
    pub fn new(id: impl Into<ElementId>, model: &Entity<WallpaperModel>, recipe: Option<Recipe>) -> Self {
        Self { id: id.into(), model: model.clone(), recipe, light: 1.0 }
    }

    /// 1 for a page, more where the wash is all there is to see.
    pub fn light(mut self, light: f32) -> Self {
        self.light = light;
        self
    }
}

type Key = (Recipe, u32, u32);

/// The last few, so the page that opens next stands in the same room from its first frame.
#[derive(Default)]
pub(super) struct Made(Vec<(Key, Arc<Sheet>)>);

impl Global for Made {}

impl Made {
    pub fn clear(&mut self) {
        self.0.clear();
    }
}

struct State {
    key: Option<Key>,
    layers: Layers,
    making: Option<Task<()>>,
}

/// As high as the picture it is made from.
const HEIGHT: u32 = 320;
/// As wide as the room is drawn. It has nothing in it that needs more.
const WIDTH: usize = 960;

impl RenderOnce for Wash {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id, cx, |_, _| State { key: None, layers: Layers::new(Motion::Ease(0.6)), making: None });
        let shape = self.model.read(cx).main_display().size;
        let size = PixelSize::new((shape.aspect() * f64::from(HEIGHT)) as u32, HEIGHT);
        let key = self.recipe.map(|recipe| (recipe, size.width, self.light.to_bits()));
        let layers = state.update(cx, |state, cx| {
            if state.key != key {
                state.key.clone_from(&key);
                state.change(key, size, self.light, &self.model, cx);
            }
            state.layers.elements(Fit::default(), window)
        });
        div().absolute().inset_0().overflow_hidden().bg(ground()).children(layers)
    }
}

impl State {
    fn change(&mut self, key: Option<Key>, size: PixelSize, light: f32, model: &Entity<WallpaperModel>, cx: &mut Context<Self>) {
        let Some(key) = key else {
            self.layers.clear();
            self.making = None;
            return;
        };
        let made = cx.default_global::<Made>().0.iter().find(|(known, _)| *known == key).map(|(_, image)| image.clone());
        if let Some(made) = made {
            self.making = None;
            return self.layers.put(made, !self.layers.is_empty());
        }
        let cache = model.read(cx).cache().clone();
        let (recipe, dark) = (key.0.clone(), Rgba::from(ground()));
        let drawn = cx.background_executor().spawn(async move {
            let small = cache.thumbnail(&recipe, size, true, &Cancel::new()).ok()?;
            Sheet::new(&wash(&small, light, [dark.r, dark.g, dark.b])?)
        });
        self.making = Some(cx.spawn(async move |this, cx| {
            let Some(image) = drawn.await else { return };
            this.update(cx, |this, cx| {
                let made = &mut cx.default_global::<Made>().0;
                made.truncate(3);
                made.insert(0, (key, image.clone()));
                this.layers.put(image, true);
                cx.notify();
            })
            .ok();
        }));
    }
}

/// The blur is this fine. At the size it is made in, that is a deviation of 12 pixels.
const COARSE: usize = 180;
const SIGMA: f32 = 64.0 * COARSE as f32 / WIDTH as f32;

/// Bright pictures are dimmed more than dark ones. A little noise keeps the slow gradients from showing steps.
///
/// It looks like a blur of 64 at 960 pixels, with colours at 135 %, over the ground.
fn wash(small: &Drawn, light: f32, ground: [f32; 3]) -> Option<Drawn> {
    let (from_width, from_height) = (small.width, small.height);
    if from_width == 0 || from_height == 0 {
        return None;
    }
    let (width, height) = (COARSE, (COARSE * from_height).div_ceil(from_width).max(2));
    let soft = blurred(&shrunk(small, width, height), width, height);
    // Blurring doesn't change the average.
    let mean = |channel: usize| small.bgra.iter().skip(2 - channel).step_by(4).map(|byte| u64::from(*byte)).sum::<u64>() as f32;
    let pixels = (from_width * from_height) as f32 * 255.0;
    let brightness = (0.299 * mean(0) + 0.587 * mean(1) + 0.114 * mean(2)) / pixels;
    let share = (0.092 * light / brightness.max(0.05)).min(0.34 * light).min(0.9);

    let mixed: Vec<[f32; 3]> = soft
        .iter()
        .map(|color| {
            let grey = 0.2126 * color[0] + 0.7152 * color[1] + 0.0722 * color[2];
            std::array::from_fn(|at| {
                let strong = (grey + (color[at] - grey) * 1.35).clamp(0.0, 1.0);
                ground[at] + (strong - ground[at]) * share
            })
        })
        .collect();

    let out_height = (WIDTH * from_height / from_width).max(1);
    let mut bgra = Vec::with_capacity(WIDTH * out_height * 4);
    let mut noise = 0x9E37_79B9_u32;
    let place = |at: usize, out: usize, size: usize| ((at as f32 + 0.5) * size as f32 / out as f32 - 0.5).clamp(0.0, (size - 1) as f32);
    for y in 0..out_height {
        let (row, down) = split(place(y, out_height, height), height);
        for x in 0..WIDTH {
            let (column, right) = split(place(x, WIDTH, width), width);
            // xorshift: only has to look even.
            noise ^= noise << 13;
            noise ^= noise >> 17;
            noise ^= noise << 5;
            let grain = (noise >> 8) as f32 / (1 << 24) as f32 * 0.02;
            let color: [f32; 3] = std::array::from_fn(|at| {
                let line = |row: usize| {
                    let (a, b) = (mixed[row * width + column][at], mixed[row * width + (column + 1).min(width - 1)][at]);
                    a + (b - a) * right
                };
                let (a, b) = (line(row), line((row + 1).min(height - 1)));
                a + (b - a) * down + grain
            });
            bgra.extend([color[2], color[1], color[0]].map(|value| (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8));
            bgra.push(255);
        }
    }
    Some(Drawn::new(WIDTH, out_height, bgra.into()))
}

/// The pixel before a place, and how far it is to the next. Eased, so no edge of the coarse pixels can be seen.
fn split(place: f32, size: usize) -> (usize, f32) {
    let before = (place as usize).min(size - 1);
    (before, place - before as f32)
}

/// Every pixel the average of the ones it covers.
fn shrunk(small: &Drawn, width: usize, height: usize) -> Vec<[f32; 3]> {
    let range = |at: usize, out: usize, size: usize| {
        let from = at * size / out;
        from..((at + 1) * size).div_ceil(out).clamp(from + 1, size)
    };
    let mut out = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            let (mut sum, mut count) = ([0.0_f32; 3], 0.0);
            for row in range(y, height, small.height) {
                for column in range(x, width, small.width) {
                    let [b, g, r, _] = small.pixel(column, row);
                    for (sum, value) in sum.iter_mut().zip([r, g, b]) {
                        *sum += f32::from(value) / 255.0;
                    }
                    count += 1.0;
                }
            }
            out.push(sum.map(|sum| sum / count));
        }
    }
    out
}

/// A Gaussian blur, first along the rows, then along the columns. Past the edges the outermost pixels go on.
fn blurred(pixels: &[[f32; 3]], width: usize, height: usize) -> Vec<[f32; 3]> {
    let reach = (SIGMA * 3.0).ceil() as isize;
    let mut weights: Vec<f32> = (-reach..=reach).map(|at| (-((at * at) as f32) / (2.0 * SIGMA * SIGMA)).exp()).collect();
    let sum: f32 = weights.iter().sum();
    weights.iter_mut().for_each(|weight| *weight /= sum);
    let pass = |from: &[[f32; 3]], step: (isize, isize)| -> Vec<[f32; 3]> {
        let mut out = Vec::with_capacity(from.len());
        for y in 0..height as isize {
            for x in 0..width as isize {
                let mut color = [0.0_f32; 3];
                for (at, weight) in (-reach..=reach).zip(&weights) {
                    let column = (x + at * step.0).clamp(0, width as isize - 1) as usize;
                    let row = (y + at * step.1).clamp(0, height as isize - 1) as usize;
                    for (sum, value) in color.iter_mut().zip(from[row * width + column]) {
                        *sum += value * weight;
                    }
                }
                out.push(color);
            }
        }
        out
    };
    pass(&pass(pixels, (1, 0)), (0, 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(color: [u8; 3], width: usize, height: usize) -> Drawn {
        let pixel = [color[2], color[1], color[0], 255];
        Drawn::new(width, height, pixel.repeat(width * height).into())
    }

    /// A white picture stays far under the words on it, a dark one keeps a third of itself.
    #[test]
    fn bright_pictures_are_dimmed_more() {
        let ground = [0.08, 0.07, 0.07];
        let middle = |color: [u8; 3], light: f32| {
            let made = wash(&plain(color, 495, 320), light, ground).unwrap();
            assert_eq!((made.width, made.height), (960, 620));
            let [b, g, r, a] = made.pixel(480, 300);
            assert_eq!(a, 255);
            [r, g, b].map(|value| f32::from(value) / 255.0)
        };
        let white = middle([255; 3], 1.0);
        assert!(white.iter().all(|value| (0.15..0.19).contains(value)), "{white:?}");
        let dim = middle([40, 20, 20], 1.0);
        assert!(dim[0] > dim[1] && dim[0] < 0.16, "{dim:?}");
        assert!(middle([255; 3], 2.1)[0] > white[0] + 0.05);
    }

    #[test]
    fn the_blur_keeps_the_average_and_leaves_no_edge() {
        let (width, height) = (COARSE, 112);
        let halves: Vec<[f32; 3]> = (0..width * height).map(|at| if at % width < width / 2 { [0.0; 3] } else { [1.0; 3] }).collect();
        let soft = blurred(&halves, width, height);
        let average = soft.iter().map(|color| color[0]).sum::<f32>() / soft.len() as f32;
        assert!((average - 0.5).abs() < 0.01);
        let row = &soft[..width];
        assert!(row.windows(2).all(|pair| pair[1][0] >= pair[0][0] - 1e-4 && pair[1][0] - pair[0][0] < 0.05));
    }
}

use std::sync::Arc;

use freshcoat_kit::{EffectKind, PixelSize, Recipe};
use freshcoat_model::WallpaperModel;
use freshcoat_render::{Cancel, Drawn, Quality};
use freshcoat_ui::{FADE, theme::ground};
use gpui::{Context, Entity, IntoElement, ParentElement, Render, RenderImage, Rgba, Styled, Task, Window, div};

use crate::{
    look::colors_of,
    sheets::{Sheets, image},
};

/// The picture without its words and out of focus: what is around the screen while it stands back.
pub struct Soft {
    model: Entity<WallpaperModel>,
    recipe: Option<Recipe>,
    sheets: Sheets,
    making: Option<Task<()>>,
}

impl Soft {
    pub fn new(model: &Entity<WallpaperModel>) -> Self {
        Self { model: model.clone(), recipe: None, sheets: Sheets::new(FADE), making: None }
    }

    pub fn show(&mut self, recipe: &Recipe, cx: &mut Context<Self>) {
        let mut wordless = Recipe { grain: 0.0, ..recipe.clone() };
        wordless.layers.retain(|layer| !matches!(layer.kind, EffectKind::Text | EffectKind::Ascii));
        if self.recipe.as_ref() == Some(&wordless) {
            return;
        }
        self.recipe = Some(wordless.clone());
        let cache = self.model.read(cx).cache().clone();
        let made = cx.background_executor().spawn(async move {
            let size = PixelSize::new(320, 200);
            let small = cache.renderer.image(&wordless, size, Quality::Draft, &*cache.shelf, &Cancel::new()).ok()?.drawn().ok()?;
            blurred(&small)
        });
        self.making = Some(cx.spawn(async move |this, cx| {
            let Some(image) = made.await else { return };
            this.update(cx, |own, cx| {
                own.sheets.put(image, true);
                cx.notify();
            })
            .ok();
        }));
    }
}

impl Render for Soft {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let colors = self.recipe.as_ref().filter(|_| self.sheets.is_empty()).map(|recipe| colors_of(recipe, 0.0));
        div()
            .absolute()
            .inset_0()
            .children(
                colors.map(|colors| div().absolute().inset_0().child(colors).child(div().absolute().inset_0().bg(ground().opacity(0.5)))),
            )
            .children(self.sheets.elements(0.0, window))
    }
}

type Color = [f32; 3];

/// A blur of 22 pixels at 320 × 200 with half of the ground over it, made at a quarter of that and drawn large with a trace
/// of noise, so the slow gradients show no steps.
fn blurred(small: &Drawn) -> Option<Arc<RenderImage>> {
    const COARSE: (usize, usize) = (80, 50);
    const OUT: (usize, usize) = (960, 600);
    const SIGMA: f32 = 22.0 / 4.0;
    let (width, height) = COARSE;
    let (across, down) = (small.width / width, small.height / height);
    let share = 1.0 / (across * down).max(1) as f32 / 255.0;
    let mut pixels: Vec<Color> = Vec::with_capacity(width * height);
    for at in 0..width * height {
        let mut sum = [0.0; 3];
        for part in 0..across * down {
            let pixel = small.pixel(at % width * across + part % across, at / width * down + part / across);
            for (sum, value) in sum.iter_mut().zip(pixel) {
                *sum += f32::from(value) * share;
            }
        }
        pixels.push(sum);
    }
    let reach = (SIGMA * 3.0) as isize;
    let weights: Vec<f32> = (-reach..=reach).map(|at| (-(at * at) as f32 / (2.0 * SIGMA * SIGMA)).exp()).collect();
    let whole: f32 = weights.iter().sum();
    let pass = |from: &[Color], (right, below): (isize, isize)| -> Vec<Color> {
        let color = |at: usize| {
            let (x, y) = ((at % width) as isize, (at / width) as isize);
            let mut sum = [0.0; 3];
            for (step, weight) in (-reach..=reach).zip(&weights) {
                let column = (x + step * right).clamp(0, width as isize - 1) as usize;
                let row = (y + step * below).clamp(0, height as isize - 1) as usize;
                for (sum, value) in sum.iter_mut().zip(from[row * width + column]) {
                    *sum += value * weight / whole;
                }
            }
            sum
        };
        (0..width * height).map(color).collect()
    };
    let soft = pass(&pass(&pixels, (1, 0)), (0, 1));

    let dark = Rgba::from(ground());
    let dark = [dark.b, dark.g, dark.r];
    let place = |at: usize, out: usize, size: usize| {
        let place = ((at as f32 + 0.5) * size as f32 / out as f32 - 0.5).clamp(0.0, (size - 1) as f32);
        (place as usize, (place as usize + 1).min(size - 1), place.fract())
    };
    let mut noise = 0x9E37_79B9_u32;
    let mut bgra = Vec::with_capacity(OUT.0 * OUT.1 * 4);
    for y in 0..OUT.1 {
        let (row, next, down) = place(y, OUT.1, height);
        for x in 0..OUT.0 {
            let (column, beside, right) = place(x, OUT.0, width);
            noise ^= noise << 13;
            noise ^= noise >> 17;
            noise ^= noise << 5;
            let grain = ((noise >> 8) as f32 / (1 << 24) as f32 - 0.5) * 0.016;
            for channel in 0..3 {
                let line = |row: usize| {
                    let (a, b) = (soft[row * width + column][channel], soft[row * width + beside][channel]);
                    a + (b - a) * right
                };
                let (a, b) = (line(row), line(next));
                let value = (a + (b - a) * down + dark[channel]) / 2.0 + grain;
                bgra.push((value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            }
            bgra.push(255);
        }
    }
    image(&Drawn::new(OUT.0, OUT.1, bgra.into()))
}

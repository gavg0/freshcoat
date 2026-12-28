//! What is on the tiles of a drum, and the streaks they become when it turns fast.

use std::sync::Arc;

use freshcoat_kit::{PixelSize, RGB};
use freshcoat_model::{Images, WallpaperModel};
use freshcoat_render::{Drawn, Priority};
use freshcoat_ui::motion::smoothstep;

use gpui::{App, Context, Entity, RenderImage, Task};
use image::{Frame, RgbaImage};

use super::parts::Item;

const DRAWN: PixelSize = PixelSize { width: 472, height: 294 };
/// A streak is that many times as high as its tile, so it runs into its neighbours.
pub const STREAK: f32 = 3.0;
const STREAKED: [usize; 2] = [118, 42];

#[derive(Clone)]
pub struct Tile {
    /// None for colours, which are painted.
    pub picture: Option<Arc<RenderImage>>,
    pub streak: Arc<RenderImage>,
}

impl Tile {
    /// The window has copies of both until it is told.
    fn clear(self, cx: &mut App) {
        self.picture.into_iter().chain([self.streak]).for_each(|image| cx.drop_image(image, None));
    }
}

/// The tiles of the drums, each drawn once for as long as the page is open.
pub struct Tiles {
    tiles: [Vec<Option<Tile>>; 3],
    tasks: Vec<Task<()>>,
}

impl Tiles {
    pub fn new(model: &Entity<WallpaperModel>, items: &[Vec<Item>; 3], cx: &mut Context<Self>) -> Self {
        cx.on_release(|own, cx| {
            own.tiles.iter_mut().flatten().filter_map(Option::take).for_each(|tile| tile.clear(cx));
        })
        .detach();
        let mut own = Self { tiles: items.each_ref().map(|items| vec![None; items.len()]), tasks: Vec::new() };
        let pool = model.read(cx).pool.clone();
        for (drum, items) in items.iter().enumerate() {
            for (index, item) in items.iter().enumerate() {
                let Some(recipe) = item.drawing() else {
                    own.colors(drum, index, item, cx);
                    continue;
                };
                let pending = pool.thumbnail(&recipe, DRAWN, true, Priority::Ahead);
                own.tasks.push(cx.spawn(async move |own, cx| {
                    let Ok(drawn) = pending.get().await else { return };
                    let (streak, drawn) = cx.background_executor().spawn(async move { (streak(&drawn), drawn) }).await;
                    own.update(cx, |own, cx| {
                        let picture = Images::of(&drawn, cx);
                        own.tiles[drum][index] = streak.map(|streak| Tile { picture, streak });
                        cx.notify();
                    })
                    .ok();
                }));
            }
        }
        own
    }

    /// Colours that came later.
    pub fn colors(&mut self, drum: usize, index: usize, item: &Item, cx: &mut App) {
        let Item::Colors(colors, _) = item else { return };
        let tiles = &mut self.tiles[drum];
        tiles.resize(tiles.len().max(index + 1), None);
        let tile = streaked(&banded(colors)).map(|streak| Tile { picture: None, streak });
        if let Some(before) = std::mem::replace(&mut tiles[index], tile) {
            before.clear(cx);
        }
    }

    pub fn get(&self, drum: usize, index: usize) -> Option<&Tile> {
        self.tiles[drum].get(index)?.as_ref()
    }
}

fn banded(colors: &[RGB; 5]) -> [Vec<u8>; 1] {
    let row = (0..STREAKED[0]).flat_map(|x| {
        let [red, green, blue] = colors[x * 5 / STREAKED[0]].bytes();
        [blue, green, red, 255]
    });
    [row.collect()]
}

fn streak(drawn: &Drawn) -> Option<Arc<RenderImage>> {
    // One row for every few of the drawing's, and a column for every few of its columns.
    let rows: Vec<Vec<u8>> = (0..STREAKED[1])
        .map(|row| {
            let top = row * drawn.height / STREAKED[1];
            let bottom = ((row + 1) * drawn.height / STREAKED[1]).max(top + 1);
            (0..STREAKED[0])
                .flat_map(|column| {
                    let x = column * drawn.width / STREAKED[0];
                    let mut sum = [0_u32; 4];
                    for y in top..bottom {
                        let at = 4 * (y * drawn.width + x);
                        (0..4).for_each(|part| sum[part] += u32::from(drawn.bgra[at + part]));
                    }
                    sum.map(|part| (part / (bottom - top) as u32) as u8)
                })
                .collect()
        })
        .collect();
    streaked(&rows)
}

/// Every column of `rows` smeared up and down: whole over its own tile, and gone without an edge a tile further.
fn streaked(rows: &[Vec<u8>]) -> Option<Arc<RenderImage>> {
    let [wide, high] = STREAKED;
    let mut pixels = vec![0_u8; wide * high * 4];
    for y in 0..high {
        // From the tile's middle, in tiles.
        let down = ((y as f32 + 0.5) / high as f32 - 0.5) * STREAK;
        let weights: Vec<f32> = (0..rows.len())
            .map(|row| {
                let there = (row as f32 + 0.5) / rows.len() as f32 - 0.5;
                (1.0 - (there - down).abs() / 1.3).max(0.0)
            })
            .collect();
        let whole: f32 = weights.iter().sum::<f32>().max(1e-6);
        let seen = smoothstep(1.5, 0.5, down.abs());
        for x in 0..wide {
            let at = 4 * (y * wide + x);
            for part in 0..3 {
                let sum: f32 = rows.iter().zip(&weights).map(|(row, weight)| f32::from(row[4 * x + part]) * weight).sum();
                pixels[at + part] = (sum / whole) as u8;
            }
            pixels[at + 3] = (seen * 255.0) as u8;
        }
    }
    let pixels = RgbaImage::from_raw(wide as u32, high as u32, pixels)?;
    Some(Arc::new(RenderImage::new([Frame::new(pixels)])))
}

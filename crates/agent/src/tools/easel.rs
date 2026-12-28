//! Draws what agents want to see. One picture after the other, whoever asks: the window needs the graphics chip, too.

use async_channel::{Receiver, Sender};
use freshcoat_kit::{PixelSize, Recipe};
use freshcoat_render::{Bitmap, Cancel, Cell, ImageFormat, Quality, sheet};
use gpui::AsyncApp;

use super::Desk;
use crate::spec::Problem;

/// So many bytes a picture may have on its way. Some agents take no answer over a megabyte.
pub const ONE: usize = 680_000;
/// Every one of four in one answer.
pub const OF_FOUR: usize = 172_000;

const WIDE: usize = 1568;

#[derive(Clone)]
pub struct Turns(Sender<()>, Receiver<()>);

/// Whoever has it is on.
pub struct Turn(Sender<()>);

impl Drop for Turn {
    fn drop(&mut self) {
        self.0.try_send(()).ok();
    }
}

impl Default for Turns {
    fn default() -> Self {
        let (back, next) = async_channel::bounded(1);
        back.try_send(()).ok();
        Self(back, next)
    }
}

impl Turns {
    pub async fn mine(&self) -> Turn {
        self.1.recv().await.ok();
        Turn(self.0.clone())
    }
}

/// Nobody waits any more: the drawing stops after the picture it is at.
pub struct Stops(pub Cancel);

impl Drop for Stops {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

/// What stands in one place of a sheet.
pub struct Sketch {
    /// None: there is nothing to see, and the words say why.
    pub recipe: Option<Recipe>,
    pub words: String,
}

impl Sketch {
    pub fn new(recipe: Recipe, words: impl Into<String>) -> Self {
        Self { recipe: Some(recipe), words: words.into() }
    }
}

/// How many stand beside each other.
pub fn across(count: usize) -> usize {
    match count {
        0 | 1 => 1,
        2..=4 => 2,
        5..=9 => 3,
        10..=12 => 4,
        13..=35 => 5,
        _ => 6,
    }
}

/// One picture is drawn large, several stand on a sheet with their words, all with the main display's shape. A JPEG of `most`
/// bytes at most, and what went wrong.
pub async fn drawn(desk: &Desk, sketches: Vec<Sketch>, most: usize, cx: &mut AsyncApp) -> Result<(Vec<u8>, Vec<Problem>), Problem> {
    let (cache, aspect) = desk.model.read_with(cx, |model, _| {
        let size = model.main_display().size;
        (model.cache().clone(), f64::from(size.width) / f64::from(size.height.max(1)))
    });
    let columns = across(sketches.len());
    let is_alone = sketches.len() == 1;
    let wide = if is_alone { WIDE - 32 } else { (WIDE - 16) / columns - 16 };
    let size = PixelSize::new(wide as u32, (wide as f64 / aspect.clamp(1.2, 2.6)).round() as u32);
    let stops = Stops(Cancel::new());
    let (cancel, turns) = (stops.0.clone(), desk.turns.clone());
    let (mut cells, mut problems) = (Vec::with_capacity(sketches.len()), Vec::new());
    for Sketch { recipe, words } in sketches {
        let picture = match recipe {
            None => None,
            Some(recipe) => {
                let turn = turns.mine().await;
                let (cache, cancel) = (cache.clone(), cancel.clone());
                let drawing = cx.background_executor().spawn(async move {
                    let _turn = turn;
                    cache.renderer.image(&recipe, size, Quality::Full, &*cache.shelf, &cancel)
                });
                match drawing.await {
                    Ok(picture) => Some(picture),
                    Err(error) => {
                        problems.push(format!("{words} couldn't be drawn: {error}"));
                        None
                    }
                }
            }
        };
        cells.push(Cell { picture, words });
    }
    let made = cx.background_executor().spawn(async move {
        let whole = match (&cells[..], is_alone) {
            ([Cell { picture: Some(picture), .. }], true) => picture.clone(),
            _ => sheet(&cells, columns, size)?,
        };
        encoded(&whole, most)
    });
    let jpeg = made.await.map_err(|error| format!("The picture couldn't be made: {error}"))?;
    drop(stops);
    Ok((jpeg, problems))
}

fn encoded(picture: &Bitmap, most: usize) -> Result<Vec<u8>, freshcoat_render::RenderError> {
    let mut jpeg = Vec::new();
    for quality in [0.88, 0.78, 0.64, 0.5, 0.35, 0.2] {
        jpeg = picture.encoded_as(ImageFormat::Jpeg, quality)?;
        if jpeg.len() <= most {
            break;
        }
    }
    Ok(jpeg)
}

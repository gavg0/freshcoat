use freshcoat_kit::{Palette, PhotoBase, RGB, Recipe};
use freshcoat_model::{Detail, photo_colors, picture};
use freshcoat_render::PhotoFile;
use freshcoat_render::PhotoSource;
use freshcoat_ui::look;
use gpui::{App, Context, IntoElement, ParentElement, Render, Styled, Task, Window, div, px};

use super::{choice, grid};
use crate::{actions::Around, paint::bands};

const ROUND: (f32, f32) = (look::STRIP_RADIUS, look::STRIP_RADIUS);

pub struct Colours {
    around: Around,
    of_photo: Option<[RGB; 5]>,
    _reads: Option<Task<()>>,
}

impl Colours {
    pub fn new(around: Around, cx: &mut Context<Self>) -> Self {
        cx.observe(&around.wall, |_, _, cx| cx.notify()).detach();
        let photo = around.wall.read(cx).photo.as_ref().map(|photo| photo.photo.clone());
        let reads = photo.map(|photo| Self::read(&around, photo, cx));
        Self { around, of_photo: None, _reads: reads }
    }

    fn read(around: &Around, photo: PhotoBase, cx: &mut Context<Self>) -> Task<()> {
        let shelf = around.model.read(cx).cache().shelf.clone();
        let colors = cx.background_executor().spawn(async move {
            let file = shelf.file(&photo.source)?;
            let count = PhotoFile::info(&file)?.frames.max(1) as i64;
            let drawn = PhotoFile::load(&file, photo.frame.clamp(0, count - 1), 400).ok()?.drawn().ok()?;
            Some(photo_colors(&drawn))
        });
        cx.spawn(async move |this, cx| {
            let colors = colors.await;
            this.update(cx, |this, cx| {
                this.of_photo = colors;
                cx.notify();
            })
            .ok();
        })
    }

    /// The colours of the photo on the wall.
    fn source(&self, cx: &App) -> Option<(String, Recipe, [RGB; 5])> {
        let photo = self.around.wall.read(cx).photo.as_ref()?;
        self.of_photo.map(|colors| (photo.name.clone(), Recipe::plain(photo.photo.clone()), colors))
    }
}

impl Render for Colours {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chosen = self.around.wall.read(cx).options.colors;
        let pick = |colors: Option<[RGB; 5]>| {
            let around = self.around.clone();
            move |_: &mut Window, cx: &mut App| around.go(cx, |wall, _| wall.change(|options| options.colors = colors))
        };
        let four = [Palette::EMBER, Palette::COBALT, Palette::MOSS, Palette::CANDY].map(|palette| palette.colors).to_vec();
        let any = choice("Any", chosen.is_none(), bands(four, ROUND), pick(None)).low();
        let from = self.source(cx).map(|(name, recipe, colors)| {
            let is_on = chosen == Some(colors) && !Palette::ALL.iter().any(|palette| palette.colors == colors);
            let part = div().absolute().left(px(44.0)).right_0().top_0().bottom_0().child(bands(vec![colors], (0.0, look::STRIP_RADIUS)));
            let whole = picture("of", &self.around.model, recipe, Detail::Small).radius(look::STRIP_RADIUS);
            let face = div().relative().size_full().child(whole).child(part);
            choice(format!("From {name}"), is_on, face, pick(Some(colors))).low().tip(format!("The colours of {name}"))
        });
        let palettes = Palette::ALL.into_iter().map(|palette| {
            choice(palette.title, chosen == Some(palette.colors), bands(vec![palette.colors], ROUND), pick(Some(palette.colors))).low()
        });
        grid(&[8, 6], window, std::iter::once(any).chain(from).chain(palettes))
    }
}

//! The soft shades that keep the words readable on whatever is drawn behind them. Place by place only as dense as the words need
//! it there, and in a deep tone of what lies there, so that a picture keeps its colours.

mod cloth;

use std::{
    cell::{LazyCell, RefCell},
    rc::Rc,
    sync::Arc,
};

use freshcoat_film::Film;
use freshcoat_render::Card;
use gpui::{App, Bounds, Corners, Div, Hsla, ParentElement, Pixels, RenderImage, Styled, Window, canvas, div, point, px};

use self::cloth::{Cloth, Patch, Seen};
use crate::{
    read::{self, Ink},
    scene::Room,
    words::Scale,
};

/// How far around the words it ends, at 1440 points: a title, a line, and a name that stands upright in a strip.
const TITLE: f32 = 380.0;
const LINE: f32 = 340.0;
const NAME: f32 = 96.0;
/// It comes and goes in so many seconds when words begin to need one or no longer do.
const COMES: f32 = 0.2;

/// A part of the window as wide as this is all of it, as far as a title is concerned.
const WHOLE: f32 = 0.9;

/// Which words it is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Under {
    Title,
    Note,
    Line,
    /// Some of a scene's own.
    Own(usize, usize),
}

/// What is known about a scene whose words need shades.
pub struct Scenery {
    pub scene: usize,
    pub rooms: Vec<Room>,
    /// If one of them is the whole window, the picture has come to stay, and the words may take another ink on it.
    pub strips: Vec<(f32, f32)>,
    /// How much of its own words is there.
    pub told: f32,
}

#[derive(Clone, Copy, Debug)]
struct Words {
    under: Under,
    room: Bounds<Pixels>,
    soft: f32,
    need: f32,
    /// How much of them is there, and how much of their shade.
    shown: f32,
    there: f32,
}

/// A shade as it was drawn for this frame.
struct Print {
    seen: Bounds<Pixels>,
    at: Bounds<Pixels>,
    image: Arc<RenderImage>,
}

#[derive(Default)]
pub struct Shades {
    words: Vec<Words>,
    /// One for each part of the window with a picture of its own.
    cloths: Vec<(usize, Cloth)>,
    prints: Vec<Print>,
    /// They leave graphics memory with the next frame.
    gone: Rc<RefCell<Vec<Arc<RenderImage>>>>,
    ink: Ink,
    /// Two pictures lie next to each other in the window.
    pub is_split: bool,
}

/// Where a title of two lines comes to lie, in shares.
fn titled(scale: Scale) -> Bounds<f32> {
    let left = scale.side() / scale.width;
    Bounds::from_corners(point(left, scale.title_top(0.0) / scale.height), point(1.0 - 2.0 * left, scale.below(2, 0.0) / scale.height))
}

impl Shades {
    /// `words` are the rooms of title, note and line. `teller` is the scene they are from.
    pub fn step(
        &mut self,
        film: &Film,
        scale: Scale,
        words: [Option<(Bounds<Pixels>, f32)>; 3],
        teller: usize,
        scenery: &[Scenery],
        dt: f32,
    ) {
        self.hear(words, scenery, scale.unit, dt);
        if film.has_failed() {
            // Dark ground everywhere, whatever the last frame was like.
            self.words.clear();
            self.ink = Ink::Cream;
        }
        self.gone.borrow_mut().extend(self.prints.drain(..).map(|print| print.image));
        // It takes a while, and between two scenes there are no words that need it.
        let is_split = self.is_split;
        let seen = LazyCell::new(|| Seen { is_split, ..Seen::new(|room| (film.light(room), film.color(room))) });
        let strips = scenery.iter().find(|own| own.scene == teller).map(|own| own.strips.as_slice()).unwrap_or_default();
        let is_wide = |(_, (left, right)): &(usize, (f32, f32))| right - left > 2.0 / scale.width;
        let mut parts: Vec<(usize, (f32, f32))> = strips.iter().copied().enumerate().filter(is_wide).collect();
        // The one that leaves keeps its ink to the end.
        if words[0].is_none_or(|(_, shown)| shown < 0.02) {
            self.ink = if parts.iter().any(|(_, (left, right))| right - left > WHOLE) {
                read::ink_on(seen.lights(titled(scale)), self.ink)
            } else {
                Ink::Cream
            };
        }
        if parts.is_empty() {
            parts.push((0, (0.0, 1.0)));
        }
        self.cloths.retain(|(index, _)| parts.iter().any(|(part, _)| part == index));
        for (index, part) in parts {
            let patches: Vec<Patch> = self.words.iter().filter_map(|words| words.within(part, scale)).collect();
            if patches.is_empty() {
                self.cloths.retain(|(cloth, _)| *cloth != index);
                continue;
            }
            let known = self.cloths.iter().position(|(cloth, _)| *cloth == index);
            let known = known.unwrap_or_else(|| {
                self.cloths.push((index, Cloth::default()));
                self.cloths.len() - 1
            });
            let cloth = &mut self.cloths[known].1;
            cloth.step(&seen, self.ink, &patches, scale, part, dt);
            self.prints.extend(cloth.print(&patches, part, scale).map(|(seen, at, image)| Print { seen, at, image: Arc::new(image) }));
        }
    }

    fn hear(&mut self, [title, note, line]: [Option<(Bounds<Pixels>, f32)>; 3], scenery: &[Scenery], unit: f32, dt: f32) {
        let new = |under, (room, shown): (Bounds<Pixels>, f32), soft: f32, need| Words {
            under,
            room,
            soft: soft * unit,
            need,
            shown,
            there: 0.0,
        };
        let page = [
            title.map(|own| new(Under::Title, own, TITLE, read::TITLE)),
            note.map(|own| new(Under::Note, own, LINE, read::LINE)),
            line.map(|own| new(Under::Line, own, LINE, read::LINE)),
        ];
        let mut wanted: Vec<Words> = page.into_iter().flatten().collect();
        for own in scenery {
            wanted.extend(own.rooms.iter().enumerate().map(|(index, room)| {
                let (soft, need) = if room.is_large { (NAME, read::TITLE) } else { (LINE, read::LINE) };
                new(Under::Own(own.scene, index), (room.at, own.told * room.shown), soft, need)
            }));
        }
        self.words.retain_mut(|words| {
            let Some(index) = wanted.iter().position(|next| next.under == words.under) else {
                words.there -= dt / COMES;
                return words.there > 0.0;
            };
            let next = wanted.swap_remove(index);
            // A title that takes the place of another begins with nothing.
            let shown = next.shown.max(words.shown - dt / COMES);
            *words = Words { there: (words.there + dt / COMES).min(1.0), shown, ..next };
            true
        });
        self.words.append(&mut wanted);
    }

    /// What title, note and line are written in, so that they need the least of a shade.
    pub fn ink(&self) -> Hsla {
        self.ink.color()
    }

    /// `holes` are prints that lie flat on the picture. They have nothing to do with the words and keep their own colours.
    pub fn elements(&self, holes: &[Bounds<Pixels>]) -> impl Iterator<Item = Div> {
        let gone = self.gone.clone();
        let clear = move |_, (), window: &mut Window, cx: &mut App| {
            gone.borrow_mut().drain(..).for_each(|image| cx.drop_image(image, Some(window)));
        };
        let prints = self.prints.iter().map(|print| {
            let (parts, at, image) = (around(print.seen, holes), print.at, print.image.clone());
            canvas(
                |_, _, _| (),
                move |_, (), window: &mut Window, _: &mut App| {
                    for part in &parts {
                        window.paint_image(*part, at, Corners::default(), image.clone(), 0, false).ok();
                    }
                },
            )
        });
        let clear = canvas(|_, _, _| (), clear);
        std::iter::once(div().absolute().size_0().child(clear))
            .chain(prints.map(|print| div().absolute().inset_0().child(print.size_full())))
    }
}

/// Where small prints lie straight on the picture. The shades spare them, but not their rounded corners.
pub fn flat(cards: &[Card], scale: Scale) -> Vec<Bounds<Pixels>> {
    let is_flat = |card: &&Card| card.turn.abs() < 1e-3 && card.curve == 0.0 && card.size[1] < 0.2 && card.shown > 0.99;
    let room = |card: &Card| {
        let half = card.size.map(|side| (side / 2.0 - 0.3 * card.radius) * scale.height);
        let [x, y] = [card.at[0] * scale.width, card.at[1] * scale.height];
        let edge = |x: f32, y: f32| point(px(x.round()), px(y.round()));
        Bounds::from_corners(edge(x - half[0], y - half[1]), edge(x + half[0], y + half[1]))
    };
    cards.iter().filter(is_flat).map(room).collect()
}

/// What is left of a room without the holes, in upright and flat pieces.
fn around(room: Bounds<Pixels>, holes: &[Bounds<Pixels>]) -> Vec<Bounds<Pixels>> {
    let mut parts = vec![room];
    for hole in holes {
        let split = parts.into_iter().flat_map(|part| {
            let cut = part.intersect(hole);
            if cut.size.width <= px(0.0) || cut.size.height <= px(0.0) {
                return vec![part];
            }
            let piece = |left, top, right, bottom| Bounds::from_corners(point(left, top), point(right, bottom));
            vec![
                piece(part.left(), part.top(), part.right(), cut.top()),
                piece(part.left(), cut.top(), cut.left(), cut.bottom()),
                piece(cut.right(), cut.top(), part.right(), cut.bottom()),
                piece(part.left(), cut.bottom(), part.right(), part.bottom()),
            ]
        });
        parts = split.filter(|part| part.size.width > px(0.0) && part.size.height > px(0.0)).collect();
    }
    parts
}

impl Words {
    /// What of them lies in this part of the window.
    fn within(&self, (left, right): (f32, f32), scale: Scale) -> Option<Patch> {
        let (left, right) = (left * scale.width, right * scale.width);
        let (from, to) = (f32::from(self.room.left()), f32::from(self.room.right()));
        let patch = Patch {
            left: from.max(left),
            right: to.min(right),
            top: self.room.top().into(),
            bottom: self.room.bottom().into(),
            soft: self.soft,
            need: self.need,
            much: self.shown * freshcoat_ui::motion::smoothstep(0.0, 1.0, self.there),
        };
        (patch.right - patch.left > 2.0 && patch.much > 0.004).then_some(patch)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use freshcoat_film::Film;
    use freshcoat_kit::PhotoBaseSource;
    use freshcoat_render::{PhotoSource, WallpaperRenderer};
    use gpui::size;

    use super::*;

    struct NoPhotos;

    impl PhotoSource for NoPhotos {
        fn file(&self, _: &PhotoBaseSource) -> Option<PathBuf> {
            None
        }
    }

    #[test]
    fn a_hole_is_left_out_and_nothing_else() {
        let room = |left: f32, top: f32, wide: f32, high: f32| Bounds::new(point(px(left), px(top)), size(px(wide), px(high)));
        let holes = [room(10.0, 10.0, 20.0, 20.0), room(40.0, 10.0, 20.0, 20.0), room(90.0, 90.0, 50.0, 50.0)];
        let parts = around(room(0.0, 0.0, 100.0, 100.0), &holes);
        let area = |of: &Bounds<Pixels>| f32::from(of.size.width) * f32::from(of.size.height);
        assert_eq!(parts.iter().map(area).sum::<f32>(), 10_000.0 - 400.0 - 400.0 - 100.0);
        assert_eq!(around(room(0.0, 0.0, 9.0, 9.0), &holes), [room(0.0, 0.0, 9.0, 9.0)]);
    }

    #[test]
    fn without_words_the_picture_is_not_looked_at() {
        let film = Film::new(WallpaperRenderer::shared(), Arc::new(NoPhotos));
        let mut shades = Shades::default();
        let title = (Bounds::new(point(px(64.0), px(78.0)), size(px(600.0), px(200.0))), 1.0);
        let mut step = |title| {
            shades.step(&film, Scale::new(1440.0, 900.0), [title, None, None], 0, &[], 0.1);
            shades.cloths.len()
        };
        assert_eq!(step(None), 0);
        assert_eq!((0..3).map(|_| step(Some(title))).last(), Some(1));
        // The shade goes a moment after them.
        assert_eq!((0..3).map(|_| step(None)).last(), Some(0));
    }

    #[test]
    fn a_title_that_is_up_when_the_picture_fails_can_be_read_on_the_ground() {
        let film = Film::new(WallpaperRenderer::shared(), Arc::new(NoPhotos));
        let mut shades = Shades { ink: Ink::Dark, ..Shades::default() };
        let title = Some((Bounds::new(point(px(64.0), px(78.0)), size(px(600.0), px(200.0))), 1.0));
        let mut step = || {
            shades.step(&film, Scale::new(1440.0, 900.0), [title, None, None], 0, &[], 0.1);
            shades.ink
        };
        assert_eq!(step(), Ink::Dark);
        film.fail();
        assert_eq!(step(), Ink::Cream);
    }
}

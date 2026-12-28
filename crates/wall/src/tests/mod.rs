//! Where things hang, what a filter leaves, choosing, and what a hand does with it.

mod drags;
mod hung;
mod look;
mod page;
mod plan;
mod selection;
mod shelf;

use std::rc::Rc;

use freshcoat_kit::{Mode, Picture, PictureSlot, Samples, SunLight, WallpaperCollection};
use freshcoat_render::{Hues, MacAccent};

use crate::shelf::{Cover, Item, is_own};

pub fn cover(id: &str, mode: Mode, count: usize) -> Cover {
    let pictures: Vec<String> = (0..count).map(|at| format!("p{at}")).collect();
    let slots = match mode {
        Mode::Sun => SunLight::ALL.into_iter().map(|light| PictureSlot::lit("p0", light)).collect(),
        _ => pictures.iter().take(Cover::MOST).cloned().map(PictureSlot::new).collect(),
    };
    let collection = WallpaperCollection { id: id.into(), mode, ..WallpaperCollection::new("Test", pictures) };
    Cover { collection, slots, on: None, is_own: is_own(id), has_dark: false, missing: Vec::new(), hues: Vec::new() }
}

pub fn covers(own: usize, brought: usize) -> Vec<Rc<Cover>> {
    let ids = (0..own).map(|at| format!("own-{at}")).chain((0..brought).map(|at| format!("starter-{at}")));
    ids.map(|id| Rc::new(cover(&id, Mode::Interval, 6))).collect()
}

pub fn item(id: &str) -> Item {
    let picture = Picture { id: id.into(), ..Picture::new(id, Samples::pictures()[0].recipe.clone()) };
    Item { picture, homes: Vec::new(), is_dark: None, hues: None, on: None, is_own: is_own(id), is_missing: false, lack: None }
}

pub fn items(own: usize, brought: usize) -> Vec<Rc<Item>> {
    let ids = (0..own).map(|at| format!("mine-{at}")).chain((0..brought).map(|at| format!("starter-p{at}")));
    ids.map(|id| Rc::new(item(&id))).collect()
}

pub fn hues(of: &[MacAccent]) -> Option<Hues> {
    Some(of.iter().copied().collect())
}

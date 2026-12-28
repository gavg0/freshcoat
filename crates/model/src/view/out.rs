//! How pictures leave Freshcoat from any page: the rows of a menu, and the files of a drag.

use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

use freshcoat_kit::{CollectionID, PictureID, PictureSlot};
use freshcoat_ui::{Item, item};
use gpui::{App, Context, Entity, ExternalDragPayload, FileDragPaths, Window};

use crate::{DraggedImage, WallpaperModel};

/// With more than these only a menu is left: every one of them is drawn as large as a screen.
const MOST: usize = 20;
/// How long the window may stand still for the files of a very quick hand.
const LONGEST: Duration = Duration::from_secs(3);

#[derive(Clone, Debug, PartialEq)]
pub enum Leaving {
    Picture(PictureSlot),
    Pictures(Vec<PictureID>),
    Collection(CollectionID),
}

impl Leaving {
    fn pictures(&self, model: &WallpaperModel) -> Vec<PictureID> {
        match self {
            Self::Picture(slot) => vec![slot.picture.clone()],
            Self::Pictures(ids) => ids.clone(),
            Self::Collection(id) => model.collection(id).map(|collection| collection.pictures.clone()).unwrap_or_default(),
        }
    }

    /// "Copy image" for one picture, and "Export" with the two ways out.
    pub fn rows(&self, model: &Entity<WallpaperModel>, cx: &App) -> Vec<Item> {
        let copy = if let Self::Picture(slot) = self.clone() {
            let is_gone = model.read(cx).image_out(&slot).is_none();
            let model = model.clone();
            let copies = move |_: &mut Window, cx: &mut App| model.update(cx, |model, cx| model.copy_image(&slot, cx).detach());
            Some(item("Copy image").disabled(is_gone).on_pick(copies))
        } else {
            None
        };
        copy.into_iter().chain([item("Export").more(self.ways(model, cx))]).collect()
    }

    /// An image for everybody, and a file for Freshcoat.
    pub fn ways(&self, model: &Entity<WallpaperModel>, cx: &App) -> Vec<Item> {
        type Does = Box<dyn Fn(&mut WallpaperModel, &mut Context<WallpaperModel>)>;
        let pictures = self.pictures(model.read(cx));
        let is_there = |id: &PictureID| model.read(cx).picture(id).is_some_and(|picture| !model.read(cx).is_missing(&picture.recipe));
        let images = pictures.iter().filter(|id| is_there(id)).count();
        let does = |act: Does| {
            let model = model.clone();
            move |_: &mut Window, cx: &mut App| model.update(cx, |model, cx| act(model, cx))
        };
        let image: Does = match self.clone() {
            Self::Picture(slot) => Box::new(move |model, cx| model.save_image(&slot, cx)),
            _ => {
                let pictures = pictures.clone();
                Box::new(move |model, cx| model.save_images(&pictures, cx))
            }
        };
        let own: Does = match self.clone() {
            Self::Collection(id) => Box::new(move |model, cx| model.export(Vec::new(), vec![id.clone()], cx)),
            _ => Box::new(move |model, cx| model.export(pictures.clone(), Vec::new(), cx)),
        };
        let title = if images > 1 { format!("{images} images…") } else { "Image…".to_owned() };
        vec![item(title).disabled(images == 0).on_pick(does(image)), item("For Freshcoat…").on_pick(does(own))]
    }
}

/// Pictures in somebody's hand that may leave the window. Hold it in the value of the drag.
#[derive(Clone, Default)]
pub struct DraggedOut(Rc<RefCell<Vec<DraggedImage>>>);

impl DraggedOut {
    /// Begins to draw their files. For `on_drag`.
    pub fn new(slots: &[PictureSlot], model: &Entity<WallpaperModel>, cx: &mut App) -> Self {
        let slots = if slots.len() > MOST { &[] } else { slots };
        let images = model.update(cx, |model, cx| slots.iter().filter_map(|slot| model.drag_image(slot, cx)).collect());
        Self(Rc::new(RefCell::new(images)))
    }

    /// For `external_drag_payload`, when the pointer leaves the window.
    pub fn payload(&self) -> Option<ExternalDragPayload> {
        let until = Instant::now() + LONGEST;
        let images = self.0.borrow();
        let files: Vec<_> = images.iter().filter_map(|image| image.file(until)).map(|file| (file, false)).collect();
        (!files.is_empty()).then(|| ExternalDragPayload::Files(FileDragPaths::new(files)))
    }
}

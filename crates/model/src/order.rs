use freshcoat_kit::{CollectionID, PictureID};

/// What is dragged from the library of an open collection. A macOS wallpaper that isn't in the library yet only gets there
/// when it is dropped.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RingItem {
    Picture(PictureID),
    Mac(String),
}

/// What is dragged between the pages' own places.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum WallpaperDrag {
    Picture(PictureID),
    Collection(CollectionID),
}

pub struct RingOrder;

impl RingOrder {
    /// `index` counts the shown pictures without this one, because it is lifted out before it lands. Ids in the list that
    /// aren't shown (deleted pictures that may come back) keep their place.
    pub fn placed(id: &str, pictures: &[PictureID], shown: &[PictureID], index: usize) -> Vec<PictureID> {
        let mut rest: Vec<PictureID> = pictures.iter().filter(|other| *other != id).cloned().collect();
        let next = shown.iter().filter(|other| *other != id).nth(index);
        let at = next.and_then(|next| rest.iter().position(|other| other == next)).unwrap_or(rest.len());
        rest.insert(at, id.to_owned());
        rest
    }
}

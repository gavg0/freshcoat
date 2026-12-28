//! Where what is kept goes. Another place is for what is kept from then on, and a notice offers to move what was kept before.

use std::collections::BTreeSet;

use freshcoat_kit::{CollectionID, PictureID, WallpaperCollection};
use freshcoat_model::WallpaperModel;
use gpui::{App, Context, Entity};

use crate::{ShuffleWall, keeping::has, wall::Kept};

/// The ones that aren't in `to` yet, or that are still where they were put when `to` is the library alone. Deleted ones are
/// left out.
fn movable(kept: &[Kept], to: Option<&CollectionID>, model: &WallpaperModel) -> Vec<Kept> {
    let moves = |kept: &&Kept| match to {
        Some(_) => has(model, to, &kept.id) == Some(false),
        None => kept.joined.iter().any(|from| has(model, Some(from), &kept.id) == Some(true)),
    };
    kept.iter().filter(|kept| model.picture(&kept.id).is_some()).filter(moves).cloned().collect()
}

/// All of them, or none when something couldn't be saved.
fn move_all(these: &[Kept], to: Option<&CollectionID>, model: &mut WallpaperModel, cx: &mut Context<WallpaperModel>) -> bool {
    let from: BTreeSet<&CollectionID> = these.iter().flat_map(|kept| &kept.joined).filter(|from| Some(*from) != to).collect();
    let before: Vec<WallpaperCollection> = from.iter().copied().chain(to).filter_map(|id| model.collection(id)).cloned().collect();
    let ids: Vec<PictureID> = these.iter().map(|kept| kept.id.clone()).collect();
    let has_moved = to.is_none_or(|to| model.add(&ids, to, None, cx))
        && from.iter().all(|from| {
            let own = these.iter().filter(|kept| kept.joined.contains(from)).map(|kept| kept.id.clone()).collect();
            model.unlist(&own, from, None, cx)
        });
    if !has_moved {
        for before in before {
            if model.collection(&before.id).is_some_and(|now| *now != before) {
                model.save_collection(&before, cx);
            }
        }
    }
    has_moved
}

impl ShuffleWall {
    /// What is kept from now on goes there. What was kept before stays where it is, unless somebody takes the offer.
    pub fn keep_into(own: &Entity<Self>, next: Option<CollectionID>, model: &Entity<WallpaperModel>, cx: &mut App) {
        let (these, last) = own.update(cx, |wall, cx| {
            wall.collection.clone_from(&next);
            cx.notify();
            (movable(&wall.tray, next.as_ref(), model.read(cx)), wall.offer.take())
        });
        let wall = own.downgrade();
        let offer = model.update(cx, |model, cx| {
            if let Some(last) = last {
                model.drop_notice(last, cx);
            }
            let place = match &next {
                Some(id) => &model.collection(id)?.name,
                None => "the library only",
            };
            let text = format!("New ones go to {place}");
            let action = match these.len() {
                0 => return None,
                1 => "Move it too".to_owned(),
                count => format!("Move these {count} too"),
            };
            model.show_with(text, action, cx, move |model, cx| {
                let these = movable(&these, next.as_ref(), model);
                if these.is_empty() || !move_all(&these, next.as_ref(), model, cx) {
                    return;
                }
                let place = next.as_ref().and_then(|id| model.collection(id)).map(|collection| collection.name.as_str());
                let what = match these.as_slice() {
                    [one] => model.picture(&one.id).map_or_else(String::new, |picture| picture.name.clone()),
                    many => format!("{} pictures", many.len()),
                };
                let text = match (place, these.len()) {
                    (Some(place), _) => format!("{what} moved to {place}"),
                    (None, 1) => format!("{what} is only in the library now"),
                    (None, _) => format!("{what} are only in the library now"),
                };
                model.show_step(text, cx);
                let Some((wall, to)) = wall.upgrade().zip(next.clone()) else { return };
                wall.update(cx, |wall, cx| {
                    let has_moved = |kept: &Kept| these.iter().any(|moved| moved.id == kept.id) && !kept.joined.contains(&to);
                    wall.tray.iter_mut().filter(|kept| has_moved(kept)).for_each(|kept| kept.joined.push(to.clone()));
                    cx.notify();
                });
            });
            model.notice().map(|notice| notice.id)
        });
        own.update(cx, |wall, _| wall.offer = offer);
    }

    /// The place everything in the tray is in, or None when they are here and there.
    pub(crate) fn place_of_all<'a>(&self, model: &'a WallpaperModel) -> Option<&'a str> {
        let place = model.collection(self.collection.as_ref()?)?;
        self.kept(model).iter().all(|kept| place.pictures.contains(&kept.id)).then_some(&*place.name)
    }
}

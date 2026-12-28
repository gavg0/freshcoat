use freshcoat_kit::Showing;
use freshcoat_model::{PhotoInHand, WallpaperModel};
use gpui::Context;

/// A photo or video that came alone: kept as it is, with a way back. Several say so themselves.
pub fn keep_one(photo: &PhotoInHand, model: &mut WallpaperModel, cx: &mut Context<WallpaperModel>) -> Option<Showing> {
    let known = model.pictures().len();
    let picture = model.keep_photo(photo, cx);
    // Copied for nothing when it couldn't be saved. That was said.
    let is_kept = model.picture(&picture.id).is_some();
    if model.photo_in_hand.as_ref().is_some_and(|hand| hand.photo.source == photo.photo.source) {
        model.photo_in_hand = None;
    }
    model.put_photos_down(std::slice::from_ref(photo), cx);
    if !is_kept {
        return None;
    }
    let problem = model.notice().filter(|notice| notice.is_problem).map(|notice| notice.text.clone());
    if model.pictures().len() > known {
        let kept = picture.clone();
        let undo = move |model: &mut WallpaperModel, cx: &mut Context<WallpaperModel>| _ = model.unkeep(&kept, cx);
        // Another file that came along couldn't be read.
        let text = format!("Added {}", picture.name);
        model.show_with(problem.map_or(text.clone(), |problem| format!("{text}. {problem}")), "Undo", cx, undo);
    } else {
        model.show(format!("{} is in the library already", picture.name), cx);
    }
    Some(Showing::Picture(picture.id))
}

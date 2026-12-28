//! Scenes with files in them, which take a moment: a video, a photo that is lost, and several that just came.

use std::path::{Path, PathBuf};

use freshcoat_kit::{Mode, PixelSize, Showing};
use freshcoat_model::{WallpaperModel, fixtures};
use freshcoat_render::{Cancel, PhotoSource};
use gpui::{App, Entity};

const CLIP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/lab/clip.mov");

fn sample(model: &WallpaperModel, starter: &str, name: &str) -> PathBuf {
    let to = model.folder.root.join("brought").join(name);
    fixtures::photo_file(model, starter, &to).ok();
    to
}

/// `video` puts one on, `lost [on|picked|in]` a photo whose file is deleted, `several` three photos into the library.
pub fn bring(what: &str, model: Entity<WallpaperModel>, picks: impl Fn(Showing, &mut App) + 'static, cx: &mut App) {
    let own = model.read(cx);
    let files = match what.split(' ').next().unwrap_or_default() {
        "video" => {
            let to = own.folder.root.join("brought/Harbour in the wind.mov");
            std::fs::create_dir_all(to.parent().expect("a folder")).ok();
            std::fs::copy(CLIP, &to).ok();
            vec![to]
        }
        "lost" => vec![sample(own, "starter-golden-pour", "Salt Marsh.jpg")],
        _ => {
            let all = [
                ("starter-golden-pour", "Evening walk.jpg"),
                ("starter-slow-halo", "At the lake.jpg"),
                ("starter-cobalt-pour", "Early.jpg"),
            ];
            all.map(|(starter, name)| sample(own, starter, name)).into()
        }
    };
    let taken = model.update(cx, |model, cx| model.take_in(files, None, cx));
    let how = what.split(' ').nth(1).unwrap_or("on").to_owned();
    let is_lost = what.starts_with("lost");
    cx.spawn(async move |cx| {
        let Some(photo) = taken.await else { return };
        let id = model.update(cx, |model, cx| {
            let id = model.keep_photo(&photo, cx).id;
            model.put_photos_down(std::slice::from_ref(&photo), cx);
            if is_lost {
                lose(&id, model, cx);
            }
            match how.as_str() {
                "on" => _ = model.put_on(Showing::Picture(id.clone()), None, cx),
                "in" => {
                    let others: Vec<_> = model.pictures().keys().filter(|other| **other != id).take(3).cloned().collect();
                    let ids = [id.clone()].into_iter().chain(others).collect();
                    let made = model.new_collection("Around the lake", ids, Mode::Interval, cx);
                    model.set(Showing::Collection(made.id), None, cx);
                }
                _ => {}
            }
            model.dismiss_notice(cx);
            id
        });
        if how == "picked" {
            cx.update(|cx| picks(Showing::Picture(id), cx));
        }
    })
    .detach();
}

/// It was drawn small before its file went.
fn lose(id: &str, model: &mut WallpaperModel, cx: &mut gpui::Context<WallpaperModel>) {
    let Some(recipe) = model.picture(id).map(|picture| picture.recipe.clone()) else { return };
    let aspect = model.main_display().size.aspect();
    let size = PixelSize::new((aspect * 320.0) as u32, 320);
    model.cache().thumbnail(&recipe, size, true, &Cancel::new()).ok();
    let file = recipe.photo().and_then(|photo| model.cache().shelf.file(&photo.source));
    // Only ever a copy in the lab's own folder.
    if let Some(file) = file.filter(|file: &PathBuf| file.starts_with(&model.folder.root as &Path)) {
        std::fs::remove_file(file).ok();
    }
    model.cache().empty_memory();
    model.refresh(cx);
}

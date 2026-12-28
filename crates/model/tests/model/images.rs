//! Pictures as normal images: into a file, a folder, onto the clipboard and out of the window.

use freshcoat_kit::{PictureSlot, PixelSize, SunLight};
use freshcoat_model::DraggedOut;
use freshcoat_render::Bitmap;
use gpui::{AsyncApp, ExternalDragPayload};

use crate::{desk::*, tests};

tests![
    an_image_is_as_large_as_the_largest_screen,
    each_ending_makes_its_own_kind_of_file,
    several_go_into_a_folder_and_replace_nothing,
    a_copy_is_a_png,
    what_is_dragged_out_has_a_file,
    a_missing_photo_says_so,
    several_are_dragged_out_together_but_not_a_whole_library,
];

fn slot(id: &str) -> PictureSlot {
    PictureSlot::new(id)
}

async fn an_image_is_as_large_as_the_largest_screen(cx: AsyncApp) {
    // 3456 × 2234 is less than a large screen would want.
    let small = Desk::new(vec![laptop()], false, cx.clone());
    assert_eq!(small.read(|model| model.image_size()), PixelSize::new(3840, 2482));
    let large = Desk::new(vec![laptop(), wide()], false, cx);
    let size = large.read(|model| (model.image_size(), wide().size));
    assert!(size.0.width >= 3840 && size.0.width >= size.1.width);
}

async fn each_ending_makes_its_own_kind_of_file(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let starts = [("png", &b"\x89PNG"[..], 0), ("jpg", &b"\xff\xd8\xff"[..], 0), ("heic", &b"ftyp"[..], 4)];
    for (ending, start, at) in starts {
        let file = desk.folder.root.join(format!("out.{ending}"));
        let image = desk.read(|model| model.image_out(&slot(BLUE))).unwrap();
        assert!(desk.go(|model, cx| model.save_image_to(file.clone(), image, cx)).await);
        assert_eq!(&std::fs::read(&file).unwrap()[at..][..start.len()], start, "{ending}");
        assert_eq!(Bitmap::read(&file).unwrap().size(), desk.read(|model| model.image_size()));
        assert_eq!(desk.notice(), Some(format!("Saved out.{ending}, 3840 × 2482")));
    }
}

async fn several_go_into_a_folder_and_replace_nothing(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let folder = desk.folder.root.join("Posters");
    let name = desk.read(|model| model.image_out(&slot(BLUE)).unwrap().name);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(format!("{name}.png")), "mine").unwrap();
    let images = |desk: &Desk| desk.read(|model| [BLUE, BLUE].map(|id| model.image_out(&slot(id)).unwrap()).to_vec());
    let these = images(&desk);
    assert_eq!(desk.go(|model, cx| model.save_images_to(folder.clone(), these, cx)).await, 2);
    assert_eq!(std::fs::read(folder.join(format!("{name}.png"))).unwrap(), b"mine");
    assert!(folder.join(format!("{name} 2.png")).exists() && folder.join(format!("{name} 3.png")).exists());
    assert_eq!(desk.notice().as_deref(), Some("Saved 2 images in Posters"));
}

/// Never onto this Mac's own clipboard: outside the app it goes into a file.
async fn a_copy_is_a_png(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let evening = PictureSlot::lit(BLUE, SunLight::Golden);
    assert!(desk.go(|model, cx| model.copy_image(&evening, cx)).await);
    assert!(desk.notice().unwrap().ends_with(", golden hour as an image"), "{:?}", desk.notice());
    assert_eq!(Bitmap::read(&desk.folder.root.join("copied.png")).unwrap().width, 3840);
}

async fn what_is_dragged_out_has_a_file(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let held = desk.go(|model, cx| model.drag_image(&slot(BLUE), cx)).unwrap();
    let file = held.file(std::time::Instant::now() + std::time::Duration::from_secs(20)).unwrap();
    assert!(file.ends_with(format!("{}.png", desk.read(|model| model.picture(BLUE).unwrap().name.clone()))));
    assert_eq!(Bitmap::read(&file).unwrap().width, 3840);
    std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

async fn a_missing_photo_says_so(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let photo = desk.photo("beach.png");
    let photo = desk.go(|model, cx| model.take_in(vec![photo], None, cx)).await.unwrap();
    let beach = desk.go(|model, cx| model.keep_photo(&photo, cx));
    let file = desk.read(|model| {
        freshcoat_render::PhotoSource::file(&*model.cache().shelf, &model.picture(&beach.id).unwrap().recipe.photo().unwrap().source)
    });
    std::fs::remove_file(file.unwrap()).unwrap();
    assert!(desk.read(|model| model.image_out(&slot(&beach.id)).is_none()));
    assert!(!desk.go(|model, cx| model.copy_image(&slot(&beach.id), cx)).await);
    assert_eq!(desk.notice().as_deref(), Some("Its photo is missing, so there is nothing to copy."));
}

async fn several_are_dragged_out_together_but_not_a_whole_library(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx.clone());
    let out = |slots: &[PictureSlot]| cx.clone().update(|cx| DraggedOut::new(slots, &desk.model, cx)).payload();
    let Some(ExternalDragPayload::Files(files)) = out(&[slot(BLUE), slot(HALO)]) else { panic!("two files") };
    assert_eq!(files.entries().len(), 2);
    assert!(files.entries().iter().all(|(file, is_folder)| file.exists() && !is_folder));
    assert!(out(&vec![slot(BLUE); 21]).is_none() && out(&[slot("not there")]).is_none());
}

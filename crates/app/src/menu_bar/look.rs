//! The board drawn into a file, to look at. No menu opens for it.

use std::path::Path;

use freshcoat_kit::PixelSize;
use freshcoat_model::WallpaperModel;
use freshcoat_render::Cancel;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSBitmapImageFileType};
use objc2_foundation::NSDictionary;

use super::{Pictures, board::BoardView, entries, item::Entry, slots};

/// Draws every picture first, so only labs may do this.
pub fn photograph(model: &WallpaperModel, is_dark: bool, has_pictures: bool, to: &Path) -> Result<(), String> {
    let main = MainThreadMarker::new().ok_or("not the main thread")?;
    let mut pictures = Pictures::new();
    for key in slots(model).into_iter().filter(|_| has_pictures) {
        let Some(recipe) = model.recipe(&key.0) else { continue };
        let size = PixelSize::new(key.1.0, key.1.1);
        let drawn = model.cache().thumbnail(&recipe, size, false, &Cancel::new()).map_err(|error| format!("{error:?}"))?;
        pictures.insert(key, drawn);
    }
    let board = entries(model, &pictures).into_iter().find_map(|entry| if let Entry::Board(board) = entry { Some(board) } else { None });
    let view = BoardView::new(&board.ok_or("no board")?, std::rc::Rc::new(|_| {}), main);
    // SAFETY: the names are there since macOS 10.14.
    let look = NSAppearance::appearanceNamed(unsafe { if is_dark { NSAppearanceNameDarkAqua } else { NSAppearanceNameAqua } });
    view.setAppearance(look.as_deref());
    let bitmap = view.bitmapImageRepForCachingDisplayInRect(view.bounds()).ok_or("no bitmap")?;
    view.cacheDisplayInRect_toBitmapImageRep(view.bounds(), &bitmap);
    // SAFETY: no properties are given.
    let bytes = unsafe { bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) };
    std::fs::write(to, bytes.ok_or("no picture")?.to_vec()).map_err(|error| error.to_string())
}

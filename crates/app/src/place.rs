//! Where the window was, on which display, for the next time it opens.

use std::rc::Rc;

use freshcoat_kit::WallpaperFolder;
use gpui::{App, Bounds, Pixels, PlatformDisplay, Size, Window, WindowBounds, point, px, size};
use serde::{Deserialize, Serialize};

pub const FIRST: Size<Pixels> = Size { width: px(1440.0), height: px(900.0) };
pub const LEAST: Size<Pixels> = Size { width: px(1060.0), height: px(700.0) };

/// In points from the top left corner of its display.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowPlace {
    pub display: Option<String>,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

fn file(folder: &WallpaperFolder) -> std::path::PathBuf {
    folder.root.join("window.json")
}

impl WindowPlace {
    pub fn of(window: &Window, cx: &App) -> Self {
        // For a window in full screen: where it goes back to.
        let (WindowBounds::Windowed(bounds) | WindowBounds::Maximized(bounds) | WindowBounds::Fullscreen(bounds)) = window.window_bounds();
        let display = window.display(cx).and_then(|display| display.uuid().ok()).map(|id| id.to_string());
        let [x, y, width, height] = [bounds.origin.x, bounds.origin.y, bounds.size.width, bounds.size.height].map(f32::from);
        Self { display, x, y, width, height }
    }

    pub fn read(folder: &WallpaperFolder) -> Option<Self> {
        folder.read(&file(folder))
    }

    pub fn save(&self, folder: &WallpaperFolder) {
        if let Err(error) = folder.write(self, &file(folder)) {
            eprintln!("where the window is wasn't saved: {error}");
        }
    }

    /// The display to open on and where. On another display than last time only the size stays.
    pub fn open(last: Option<Self>, cx: &App) -> (Option<Rc<dyn PlatformDisplay>>, Bounds<Pixels>) {
        let known = last.as_ref().and_then(|last| {
            let id = last.display.as_ref()?;
            cx.displays().into_iter().find(|display| display.uuid().is_ok_and(|own| own.to_string() == *id))
        });
        let stays = known.is_some();
        let display = known.or_else(|| cx.primary_display());
        let room = display.as_ref().map_or(Bounds::new(point(px(0.0), px(0.0)), FIRST), |display| display.visible_bounds());
        (display, fit(last.as_ref(), stays, room))
    }
}

/// Inside the room there is, and never smaller than a page needs.
fn fit(last: Option<&WindowPlace>, stays: bool, room: Bounds<Pixels>) -> Bounds<Pixels> {
    let is_sound = |place: &&WindowPlace| [place.x, place.y, place.width, place.height].iter().all(|number| number.is_finite());
    let last = last.filter(is_sound);
    let wanted = last.map_or(FIRST, |last| size(px(last.width), px(last.height)));
    let size =
        Size { width: wanted.width.min(room.size.width).max(LEAST.width), height: wanted.height.min(room.size.height).max(LEAST.height) };
    let spare = size_max(room.size, size);
    let origin = match last.filter(|_| stays) {
        Some(last) => point(
            px(last.x).clamp(room.origin.x, room.origin.x + spare.width),
            px(last.y).clamp(room.origin.y, room.origin.y + spare.height),
        ),
        None => point(room.origin.x + spare.width / 2.0, room.origin.y + spare.height / 2.0),
    };
    Bounds { origin, size }
}

fn size_max(room: Size<Pixels>, own: Size<Pixels>) -> Size<Pixels> {
    size((room.width - own.width).max(px(0.0)), (room.height - own.height).max(px(0.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room(wide: f32, tall: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(0.0), px(33.0)), size(px(wide), px(tall)))
    }

    fn place(x: f32, y: f32, width: f32, height: f32) -> WindowPlace {
        WindowPlace { display: None, x, y, width, height }
    }

    fn numbers(bounds: Bounds<Pixels>) -> [f32; 4] {
        [bounds.origin.x, bounds.origin.y, bounds.size.width, bounds.size.height].map(f32::from)
    }

    #[test]
    fn opens_in_the_middle_the_first_time() {
        assert_eq!(numbers(fit(None, false, room(1728.0, 1084.0))), [144.0, 125.0, 1440.0, 900.0]);
    }

    #[test]
    fn opens_where_it_was() {
        let last = place(200.0, 60.0, 1200.0, 800.0);
        assert_eq!(numbers(fit(Some(&last), true, room(1728.0, 1084.0))), [200.0, 60.0, 1200.0, 800.0]);
    }

    #[test]
    fn comes_back_from_beyond_the_edge() {
        let last = place(4000.0, -200.0, 1200.0, 800.0);
        assert_eq!(numbers(fit(Some(&last), true, room(1728.0, 1084.0))), [528.0, 33.0, 1200.0, 800.0]);
        let broken = place(f32::NAN, 0.0, 1200.0, 800.0);
        assert_eq!(numbers(fit(Some(&broken), true, room(1728.0, 1084.0))), [144.0, 125.0, 1440.0, 900.0]);
    }

    #[test]
    fn keeps_its_size_on_another_display_and_shrinks_when_it_must() {
        let last = place(200.0, 60.0, 2200.0, 1300.0);
        assert_eq!(numbers(fit(Some(&last), false, room(1512.0, 900.0))), [0.0, 33.0, 1512.0, 900.0]);
    }
}

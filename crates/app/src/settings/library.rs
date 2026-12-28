//! What the library takes on disk, and the library as a file.

use std::{
    fs,
    path::{Path, PathBuf},
};

use freshcoat_desktop::save_panel;
use freshcoat_kit::{WallpaperFolder, bundle::EXTENSION};
use freshcoat_model::{Navigator, WallpaperModel};
use freshcoat_render::DrawingFiles;
use freshcoat_ui::{FADE, Follow, Icon, SNAPPY, button, divider, fg, hot, info, lab, mono, panel, poster, sans, space, text};
use gpui::{
    App, Context, Entity, FontWeight, Hsla, IntoElement, ParentElement, Render, Styled, Subscription, Task, Window, div,
    prelude::FluentBuilder, px, relative,
};

use super::parts::{PAD, every, is_on_top, row};
use crate::ask::Ask;

/// Bytes on disk, by what they are for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Room {
    pub library: u64,
    pub photos: u64,
    pub mac: u64,
    pub drawings: u64,
}

impl Room {
    fn measure(folder: &WallpaperFolder, thumbnails: &Path) -> Self {
        let own = [folder.pictures(), folder.collections(), folder.state(), folder.status(), folder.tones()];
        Self {
            library: own.iter().map(|part| weigh(part)).sum(),
            photos: weigh(&folder.photos()) + weigh(&folder.incoming()),
            mac: weigh(&folder.mac_os()),
            drawings: DrawingFiles::new(folder.clone(), thumbnails.to_owned()).bytes() + weigh(&folder.loops()),
        }
    }

    fn parts(&self) -> [(&'static str, u64); 4] {
        [
            ("Drawn pictures", self.drawings),
            ("macOS wallpapers", self.mac),
            ("Your photos and videos", self.photos),
            ("Library", self.library),
        ]
    }

    fn total(&self) -> u64 {
        self.library + self.photos + self.mac + self.drawings
    }
}

/// A file or everything in a folder. Links count for nothing.
pub fn weigh(path: &Path) -> u64 {
    let Ok(about) = fs::symlink_metadata(path) else { return 0 };
    if about.is_dir() {
        return fs::read_dir(path).map_or(0, |files| files.flatten().map(|file| weigh(&file.path())).sum());
    }
    if about.is_file() { about.len() } else { 0 }
}

/// "412 MB", as Finder counts.
pub fn size(bytes: u64) -> String {
    let (number, unit) = size_parts(bytes);
    format!("{number} {unit}")
}

fn size_parts(bytes: u64) -> (String, &'static str) {
    let value = bytes as f64;
    match bytes {
        0 => ("0".into(), "KB"),
        1..1_000_000 => (format!("{:.0}", (value / 1e3).ceil()), "KB"),
        1_000_000..10_000_000 => (format!("{:.1}", value / 1e6), "MB"),
        10_000_000..1_000_000_000 => (format!("{:.0}", value / 1e6), "MB"),
        _ => (format!("{:.1}", value / 1e9), "GB"),
    }
}

pub struct Library {
    model: Entity<WallpaperModel>,
    navigator: Entity<Navigator>,
    asks: Asked,
    room: Option<Room>,
    /// Pictures and collections when it was measured last.
    count: (usize, usize),
    clearing: bool,
    shares: [Follow; 4],
    fade: Follow,
    measuring: Option<Task<()>>,
    _watch: ([Subscription; 2], Task<()>),
}

/// Who opens a file that was picked.
pub type Asked = std::rc::Rc<dyn Fn(Ask, &mut App)>;

impl Library {
    pub fn new(model: Entity<WallpaperModel>, navigator: Entity<Navigator>, asks: Asked, cx: &mut Context<Self>) -> Self {
        let watch = [
            // It says something ten times a second while a film is made. Only what comes or goes is worth a walk at once.
            cx.observe(&model, |own, _, cx| {
                if own.count != own.counted(cx) {
                    own.measure(cx);
                }
            }),
            cx.observe(&navigator, |own, _, cx| own.measure(cx)),
        ];
        let watch = (watch, every(5, cx, Self::measure));
        let shares = [0; 4].map(|_| Follow::new(0.0, SNAPPY));
        let mut own = Self {
            model,
            navigator,
            asks,
            room: None,
            count: (0, 0),
            clearing: false,
            shares,
            fade: Follow::new(0.0, FADE),
            measuring: None,
            _watch: watch,
        };
        own.measure(cx);
        own
    }

    fn places(&self, cx: &App) -> (WallpaperFolder, PathBuf) {
        let model = self.model.read(cx);
        (model.folder.clone(), model.cache().thumbnails().to_owned())
    }

    fn counted(&self, cx: &App) -> (usize, usize) {
        let model = self.model.read(cx);
        (model.pictures().len(), model.collections().len())
    }

    fn measure(&mut self, cx: &mut Context<Self>) {
        if self.measuring.is_some() || self.clearing || !is_on_top(&self.model, &self.navigator, cx) {
            return;
        }
        self.count = self.counted(cx);
        let (folder, thumbnails) = self.places(cx);
        let room = cx.background_executor().spawn(async move { Room::measure(&folder, &thumbnails) });
        self.measuring = Some(cx.spawn(async move |this, cx| {
            let room = room.await;
            this.update(cx, |own, cx| {
                own.measuring = None;
                own.take(room, cx);
            })
            .ok();
        }));
    }

    fn take(&mut self, room: Room, cx: &mut Context<Self>) {
        if self.room == Some(room) {
            return;
        }
        self.room = Some(room);
        self.fade.to(1.0);
        let total = room.total().max(1) as f32;
        for (share, (_, bytes)) in self.shares.iter_mut().zip(room.parts()) {
            share.to(bytes as f32 / total);
        }
        cx.notify();
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        if self.clearing {
            return;
        }
        self.clearing = true;
        let (folder, thumbnails) = self.places(cx);
        let cleared = self.model.read(cx).clear_drawings(cx);
        let room = cx.background_executor().spawn(async move {
            cleared.await;
            Room::measure(&folder, &thumbnails)
        });
        cx.spawn(async move |this, cx| {
            let room = room.await;
            this.update(cx, |own, cx| {
                own.clearing = false;
                own.take(room, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn total(&self) -> impl IntoElement + use<> {
        let (number, unit) = size_parts(self.room.map_or(0, |room| room.total()));
        div()
            .flex()
            .items_end()
            .gap(px(8.0))
            .child(poster(number, text::HEADING, 118.0))
            .child(poster(unit, text::UNIT, 118.0).color(fg().opacity(0.62)))
    }

    fn bar(&self, shares: [f32; 4]) -> impl IntoElement + use<> {
        let parts = shares.iter().zip(tints()).filter(|(share, _)| **share > 0.0005).map(|(share, tint)| {
            // Something so small that it would vanish is still there to see.
            div().h_full().min_w(px(3.0)).flex_basis(relative(*share)).rounded(px(3.0)).bg(tint)
        });
        div().h(px(10.0)).w_full().flex().gap(px(2.0)).children(parts)
    }

    fn legend(&self, room: Room) -> impl IntoElement + use<> {
        let parts = room.parts().into_iter().zip(tints()).map(|((name, bytes), tint)| {
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().flex_none().size(px(8.0)).rounded(px(4.0)).bg(tint))
                .child(sans(text::LABEL).flex_1().min_w_0().truncate().text_color(fg().opacity(0.78)).child(name))
                .child(mono(text::META).text_color(fg().opacity(0.78)).child(size(bytes)))
        });
        div().grid().grid_cols(2).gap_x(px(space::XL)).gap_y(px(space::XS)).children(parts)
    }

    fn drawings(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let bytes = self.room.map_or(0, |room| room.drawings);
        let control = button("clear", if self.clearing { "Clearing…" } else { "Clear" })
            .small()
            .disabled(self.clearing || bytes == 0)
            .on_click(cx.listener(|own, _, _, cx| own.clear(cx)));
        row(
            "drawings-note",
            format!("Drawn pictures take {}", size(bytes)),
            "Previews, pictures at your displays' size and lock screen videos. Freshcoat makes them again when needed.",
            control,
        )
    }

    fn files(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (pictures, collections) = self.counted(cx);
        let is_empty = pictures + collections == 0;
        let count = |n: usize, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
        let note = if is_empty {
            "Nothing in it yet. Bring in a .freshcoat file from another Mac.".to_owned()
        } else {
            format!("{} and {}, with the photos in them", count(collections, "collection"), count(pictures, "picture"))
        };
        let (from, asks) = (self.model.clone(), self.asks.clone());
        let buttons = div()
            .flex()
            .gap(px(space::XS))
            .child(
                button("export", "Export everything…")
                    .small()
                    .icon(Icon::Export)
                    .disabled(is_empty)
                    .on_click(move |_, _, cx| export_all(&from, cx)),
            )
            .child(button("import", "Import…").small().icon(Icon::ArrowDown).on_click(move |_, _, cx| asks(Ask::PickFiles, cx)));
        div().flex().flex_col().gap(px(space::S)).child(row("files-note", "The library as one file", note, div())).child(buttons)
    }
}

/// The colours of the four parts, in their order. What can be cleared is the loud one.
fn tints() -> [Hsla; 4] {
    [hot(), info(), fg().opacity(0.9), fg().opacity(0.45)]
}

/// Asks where, and writes the whole library into one file.
pub fn export_all(model: &Entity<WallpaperModel>, cx: &mut App) {
    let own = model.read(cx);
    let pictures: Vec<_> = own.pictures().keys().cloned().collect();
    let collections: Vec<_> = own.collections().iter().map(|collection| collection.id.clone()).collect();
    if pictures.is_empty() && collections.is_empty() {
        return model.update(cx, |model, cx| model.show("There is nothing to export yet", cx));
    }
    const NAME: &str = "Freshcoat library";
    let own_place = own.folder.root.join(format!("{NAME}.{EXTENSION}"));
    // The lab never opens a panel.
    let asked = (!lab::is_driven()).then(|| save_panel(NAME, &[EXTENSION], "Export"));
    let model = model.downgrade();
    cx.spawn(async move |cx| {
        let file = match asked {
            Some(asked) => asked.await,
            None => Some(own_place),
        };
        let Some(file) = file else { return };
        if let Ok(written) = model.update(cx, |model, cx| model.export_to(file, pictures, collections, cx)) {
            written.await;
        }
    })
    .detach();
}

/// Asks for files to bring in: photos, videos, folders and Freshcoat's own.
pub fn pick_files(asks: Asked, model: &Entity<WallpaperModel>, cx: &mut App) {
    let picked = model.read(cx).choose_photos();
    cx.spawn(async move |cx| {
        let files = picked.await;
        if !files.is_empty() {
            cx.update(|cx| asks(Ask::Files(files), cx));
        }
    })
    .detach();
}

impl Render for Library {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shares = self.shares.each_mut().map(|share| share.now(window));
        let shown = self.fade.now(window);
        panel()
            .flex()
            .flex_col()
            .gap(px(space::M))
            .p(px(PAD))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::S))
                    .child(sans(text::BODY).font_weight(FontWeight::MEDIUM).child(if self.room.is_some() {
                        "On this Mac"
                    } else {
                        "Measuring…"
                    }))
                    .child(
                        // Its room is kept while it is measured, so nothing jumps.
                        div()
                            .opacity(shown)
                            .flex()
                            .flex_col()
                            .gap(px(space::S))
                            .child(self.total())
                            .child(self.bar(shares))
                            .map(|el| el.child(self.legend(self.room.unwrap_or_default()))),
                    ),
            )
            .child(divider())
            .child(self.drawings(cx))
            .child(divider())
            .child(self.files(cx))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use freshcoat_model::{LockScreenNow, LockScreenPicture, LockScreenState, LoopState, Route, fixtures::Fixture};
    use gpui::{AppContext, TestAppContext};

    use super::*;

    #[gpui::test]
    fn it_is_measured_now_and_then_and_only_while_it_is_seen(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let fixture = Fixture { has_mac_wallpapers: false, ..Fixture::default() };
        let (model, navigator, library) = cx.update(|cx| {
            freshcoat_model::init(cx);
            let model = fixture.model(cx);
            model.update(cx, |model, cx| model.page_opened(cx));
            let navigator = cx.new(Navigator::new);
            navigator.update(cx, |navigator, cx| navigator.open(Route::Settings, cx));
            let library = cx.new(|cx| Library::new(model.clone(), navigator.clone(), std::rc::Rc::new(|_, _| {}), cx));
            (model, navigator, library)
        });
        cx.run_until_parked();
        let folder = model.read_with(cx, |model, _| model.folder.clone());
        let photos = |cx: &mut TestAppContext| library.read_with(cx, |library, _| library.room.map(|room| room.photos));
        let brings = |name: &str| {
            fs::create_dir_all(folder.photos()).unwrap();
            fs::write(folder.photos().join(name), [0; 100]).unwrap();
        };
        let films = |share: f32, cx: &mut TestAppContext| {
            let picture = LockScreenPicture {
                display: "mbp".into(),
                still: "/up.heic".into(),
                recipe: None,
                movement: LoopState::Making(share),
                is_declined: false,
                other_app: None,
            };
            fixture.driver.say_lock_screen(LockScreenNow {
                state: LockScreenState::Starting,
                pictures: vec![picture],
                ..Default::default()
            });
            cx.run_until_parked();
        };
        let passes = |cx: &mut TestAppContext| {
            cx.executor().advance_clock(Duration::from_secs(6));
            cx.run_until_parked();
        };
        assert_eq!(photos(cx), Some(0));
        brings("a.heic");
        films(0.1, cx);
        films(0.2, cx);
        assert_eq!(photos(cx), Some(0), "a film that gets on is no reason to look");
        passes(cx);
        assert_eq!(photos(cx), Some(100));

        navigator.update(cx, |navigator, cx| navigator.open(Route::LIBRARY, cx));
        brings("b.heic");
        passes(cx);
        assert_eq!(photos(cx), Some(100), "another page lies over it");
        navigator.update(cx, |navigator, cx| navigator.back(cx));
        cx.run_until_parked();
        assert_eq!(photos(cx), Some(200));
        fs::remove_dir_all(&folder.root).ok();
    }

    #[test]
    fn sizes_read_like_finders() {
        assert_eq!(size(0), "0 KB");
        assert_eq!(size(300), "1 KB");
        assert_eq!(size(48_200), "49 KB");
        assert_eq!(size(4_260_000), "4.3 MB");
        assert_eq!(size(412_000_000), "412 MB");
        assert_eq!(size(2_340_000_000), "2.3 GB");
    }

    #[test]
    fn a_folder_weighs_what_is_in_it() {
        let folder = std::env::temp_dir().join(format!("freshcoat-weigh-{}", std::process::id()));
        fs::create_dir_all(folder.join("deeper")).unwrap();
        fs::write(folder.join("a"), [0; 100]).unwrap();
        fs::write(folder.join("deeper/b"), [0; 23]).unwrap();
        assert_eq!(weigh(&folder), 123);
        assert_eq!(weigh(&folder.join("not there")), 0);
        fs::remove_dir_all(folder).ok();
    }
}

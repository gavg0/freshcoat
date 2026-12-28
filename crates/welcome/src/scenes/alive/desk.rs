//! What lies on the tired desktop: a menu bar, four files nobody has put away, and the Dock.

use std::sync::{Arc, LazyLock};

use freshcoat_kit::Date;
use freshcoat_ui::motion::smoothstep;
use gpui::{
    BoxShadow, Div, FontWeight, Hsla, ParentElement, RenderImage, Styled, Window, black, div, img, linear_color_stop, linear_gradient,
    point, px, rgb, white,
};
use image::Frame;

use crate::{
    desk::{
        mac_time::{Kind, time_of, written},
        mac_window::{SYSTEM, text},
        menu_bar::{Menus, Moves, menu_bar},
    },
    words::Scale,
};

const MENUS: Menus = Menus { app: "Finder", menus: &["File", "Edit", "View", "Go", "Window", "Help"] };

/// Each with the middle of its sheet, at 1440 points.
const FILES: [(&str, Sheet, [f32; 2]); 4] = [
    ("Untitled", Sheet::Blank, [102.0, 372.0]),
    ("Scan 14", Sheet::Scan, [210.0, 372.0]),
    ("Untitled 2", Sheet::Blank, [102.0, 476.0]),
    ("notes", Sheet::Rows, [210.0, 476.0]),
];
const SHEET: [f32; 2] = [44.0, 54.0];
/// The paint reaches so much further left in its largest wave than where its edge is, of the window's height.
const WAVE: f32 = 0.2;

/// So wide the button is with the keys beside it, in every window, and a little air.
const KEYS: f32 = 331.0;
const TILE: f32 = 40.0;
const GAP: f32 = 9.0;
const DOCK: f32 = 54.0;
const TILES: [u32; 7] = [0x3F8BFF, 0xF3F1EA, 0x37C267, 0xFFB02E, 0xFF5B50, 0x8D59FF, 0x2FB8C8];
/// Freshcoat's own icon, written by crates/app/icon/make.sh.
static ICON: LazyLock<Arc<RenderImage>> = LazyLock::new(|| {
    let mut pixels = image::load_from_memory(include_bytes!("../../../assets/icon.png")).expect("the icon is a PNG").into_rgba8();
    pixels.pixels_mut().for_each(|pixel| pixel.0.swap(0, 2));
    Arc::new(RenderImage::new([Frame::new(pixels)]))
});

#[derive(Clone, Copy)]
enum Sheet {
    Blank,
    Scan,
    Rows,
}

pub struct Desk {
    pub scale: Scale,
    /// Of the paint, in shares of the window.
    pub edge: f32,
    /// The way to the next scene.
    pub off: f32,
    pub now: Date,
    /// The film has nothing to show yet.
    pub is_early: bool,
}

/// `Face::Grey` as good as it goes, so that the desktop is there in the very first frame.
fn ground() -> Div {
    let [from, to] = [rgb(0x9AA1A6), rgb(0x6E7376)];
    div().absolute().inset_0().bg(linear_gradient(169.0, linear_color_stop(from, 0.0), linear_color_stop(to, 1.0)))
}

fn shadow(y: f32, blur: f32, alpha: f32) -> BoxShadow {
    BoxShadow { offset: point(px(0.0), px(y)), blur_radius: px(blur), spread_radius: px(0.0), color: black().opacity(alpha), inset: false }
}

impl Desk {
    pub fn element(&self, window: &Window) -> Div {
        let moves = Moves {
            shown: 1.0 - smoothstep(0.0, 0.5, self.off),
            bounce: 1.0,
            date: written(Kind::ShortDay, self.now).into(),
            time: written(Kind::Time, self.now).into(),
            widest: time_of(Kind::Time, 22 * 60 + 48).into(),
        };
        div()
            .absolute()
            .inset_0()
            .children(self.is_early.then(ground))
            .children(FILES.iter().filter_map(|file| self.file(file)))
            .child(menu_bar(&MENUS, &moves, self.scale.unit, window))
            .children((self.off < 1.0).then(|| self.dock()))
    }

    /// The paint runs over it.
    fn file(&self, (name, sheet, [x, y]): &(&'static str, Sheet, [f32; 2])) -> Option<Div> {
        let unit = self.scale.unit;
        let wave = self.edge * self.scale.width - WAVE * self.scale.height;
        let shown = smoothstep(-50.0, 30.0, wave / unit - x);
        let [wide, high] = SHEET.map(|side| side * unit);
        let size = (12.5 * unit).max(10.0);
        let paper: Hsla = rgb(0xE6E5E1).into();
        let row = |at: f32, long: f32| {
            div().absolute().left(px(wide * 0.18)).top(px(high * at)).w(px(wide * long)).h(px(1.5 * unit)).bg(black().opacity(0.2))
        };
        let inside = match sheet {
            Sheet::Blank => Vec::new(),
            Sheet::Scan => {
                vec![
                    div()
                        .absolute()
                        .left(px(wide * 0.13))
                        .right(px(wide * 0.13))
                        .top(px(high * 0.12))
                        .bottom(px(high * 0.3))
                        .bg(rgb(0xBDBCB7)),
                ]
            }
            Sheet::Rows => vec![row(0.2, 0.62), row(0.34, 0.5), row(0.48, 0.58), row(0.62, 0.3)],
        };
        let page = div().relative().flex_none().w(px(wide)).h(px(high)).rounded(px(5.0 * unit)).bg(paper).children(inside);
        let label = text(size).font_weight(FontWeight::MEDIUM).text_color(white().opacity(0.94)).child(*name);
        let column = 110.0 * unit;
        let el = div()
            .absolute()
            .left(px(x * unit - column / 2.0))
            .top(px(self.scale.height * y / 900.0 - high / 2.0))
            .w(px(column))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.0 * unit))
            .opacity(shown)
            .child(page.shadow(vec![shadow(3.0 * unit, 7.0 * unit, 0.22)]))
            .child(label);
        (shown > 0.0).then_some(el)
    }

    fn dock(&self) -> Div {
        let unit = self.scale.unit;
        let [tile, gap, high] = [TILE, GAP, DOCK].map(|side| side * unit);
        let radius = px(10.0 * unit);
        let one = || div().relative().flex_none().size(px(tile)).rounded(radius).overflow_hidden();
        let light = || div().absolute().inset_0().rounded(radius).border_1().border_color(white().opacity(0.16));
        let run = |[top, bottom]: [Hsla; 2]| linear_gradient(180.0, linear_color_stop(top, 0.0), linear_color_stop(bottom, 1.0));
        let own = one().child(img(ICON.clone()).size_full().rounded(radius)).child(light());
        let others = TILES.map(|color| {
            let color: Hsla = rgb(color).into();
            one().bg(run([Hsla { l: (color.l * 1.07).min(1.0), ..color }, Hsla { l: color.l * 0.9, ..color }])).child(light())
        });
        let wide = tile * 8.0 + gap * 7.0 + (high - tile) * 1.4;
        let gone = smoothstep(0.0, 0.55, self.off);
        // In a small window the keys beside the button would lie on it.
        let left = ((self.scale.width - wide) / 2.0).min(self.scale.width - self.scale.side() - KEYS - wide);
        div()
            .absolute()
            .left(px(left))
            .bottom(px(14.0 * unit - gone * (high + 40.0 * unit)))
            .w(px(wide))
            .h(px(high))
            .rounded(px(16.0 * unit))
            .bg(white().opacity(0.24))
            .border_1()
            .border_color(white().opacity(0.3))
            .shadow(vec![shadow(6.0 * unit, 24.0 * unit, 0.24)])
            .font_family(SYSTEM)
            .flex()
            .items_center()
            .justify_center()
            .gap(px(gap))
            .child(own)
            .children(others)
    }
}

//! The dock under a photo's finishes: what you kept, what the next wall may use, and the next wall.

use std::rc::Rc;

use freshcoat_kit::{EffectKind, Palette, RGB, ShuffleOptions, ShuffleText};
use freshcoat_model::{Detail, PhotoInHand, picture, tip_on};
use freshcoat_ui::{FADE, Icon, Paint, Phase, Presence, SANS, icon, key_cap, panel, r, slider, tipped};
use gpui::{
    AnyElement, App, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, Transformation, Window, div,
    percentage, prelude::FluentBuilder, px,
};

use crate::{
    Picker, WallTile,
    actions::Around,
    flow::{Place, first_fit, hug, line, tells},
    paint::bands,
    touch::{ROW, plate},
    tray,
};

pub const BOTTOM: f32 = 26.0;
/// From the window's bottom to the dock's upper edge.
pub const REACH: f32 = BOTTOM + ROW + 24.0;

/// What goes first when the window is narrow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Density {
    Full,
    Close,
    Bare,
    Tight,
}

impl Density {
    const ALL: [Self; 4] = [Self::Full, Self::Close, Self::Bare, Self::Tight];

    pub fn is_full(self) -> bool {
        self == Self::Full
    }

    fn has_words(self) -> bool {
        matches!(self, Self::Full | Self::Close)
    }
}

/// Where the dock and its chips are, for the pickers that open above them.
#[derive(Clone, Default)]
pub struct Places {
    pub dock: Place,
    /// Of the open picker.
    pub panel: Place,
    chips: [Place; 6],
}

impl Places {
    pub fn chip(&self, picker: Picker) -> &Place {
        &self.chips[picker as usize]
    }
}

#[derive(Clone)]
struct Dock {
    around: Around,
    places: Places,
    picker: Option<Picker>,
    options: ShuffleOptions,
    like: Option<WallTile>,
    photo: PhotoInHand,
    history: [bool; 2],
    paint: Paint,
    /// Nothing lies over the dock.
    is_calm: bool,
}

/// `paint`: the photo's own.
pub fn dock(around: &Around, places: &Places, paint: Paint, window: &Window, cx: &App) -> Option<AnyElement> {
    let wall = around.wall.read(cx);
    let photo = wall.photo.clone()?;
    let own = Rc::new(Dock {
        around: around.clone(),
        places: places.clone(),
        picker: wall.picker,
        options: wall.options.clone(),
        like: wall.like.clone(),
        photo,
        history: [wall.can_go_back(), wall.can_go_forward()],
        paint,
        is_calm: wall.is_calm(),
    });
    let turn = wall.like.as_ref().map_or(0, |like| like.id);
    let room = f32::from(window.viewport_size().width) - 32.0 - 24.0;
    let rows = first_fit(room, Density::ALL.len(), move |at| own.row(Density::ALL[at]).into_any_element());
    let panel = panel()
        .strong()
        .radius(24.0)
        .p(px(12.0))
        .text_size(px(14.0))
        .line_height(px(18.0))
        .font_family(SANS)
        .child(hug("dock", rows).on_turn(turn))
        .child(tells(&places.dock));
    Some(panel.into_any_element())
}

impl Dock {
    fn row(&self, density: Density) -> Div {
        let filters = match &self.like {
            Some(like) => vec![self.like_chip(like, density)],
            None => self.chips(density),
        };
        let gap = px(if density.is_full() { 8.0 } else { 6.0 });
        let turn = self.like.as_ref().map_or(0, |like| like.id);
        let page = (&self.around.model, &self.around.navigator);
        let kept = tray::left(&self.around, &self.places, &self.photo, self.picker, density);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(gap)
            .child(tip_on("shuffle/keep", page, kept).shown(self.is_calm))
            .child(self.photos(density))
            .child(tray::arrives(("filters", turn), div().flex().flex_none().gap(gap).children(filters)))
            .child(self.wild(density))
            .child(self.arrows())
            .child(tip_on("shuffle/new", page, self.shuffle(density)).shown(self.is_calm))
    }

    fn chips(&self, density: Density) -> Vec<AnyElement> {
        let colours = self.options.colors.map_or("Any", |colors| {
            Palette::ALL.into_iter().find(|palette| palette.colors == colors).map_or("Own", |palette| palette.title)
        });
        let effects: SharedString = match self.options.effects.as_deref() {
            None => "Any".into(),
            Some([]) => "None".into(),
            Some([one]) => EffectKind::title(*one).into(),
            Some(many) => format!("{} chosen", many.len()).into(),
        };
        let text: SharedString = match &self.options.text {
            ShuffleText::Off => "None".into(),
            ShuffleText::Some => "Some".into(),
            ShuffleText::Words(words) if words.trim().is_empty() => "Own words".into(),
            ShuffleText::Words(words) => words.replace('\n', " ").into(),
        };
        vec![
            self.chip(Picker::Colours, "Colours", colours.into(), self.options.colors, density),
            self.chip(Picker::Effects, "Effects", effects, None, density),
            self.chip(Picker::Text, "Text", text, None, density),
        ]
    }

    /// Which photo it is: another one is a click away.
    fn photos(&self, density: Density) -> AnyElement {
        let around = self.around.clone();
        let button = plate("Photos", move |ink, on| {
            let turned = Transformation::rotate(percentage(0.5 * on.clamp(0.0, 1.0)));
            let words = density.has_words().then(|| div().font_weight(FontWeight::SEMIBOLD).child("Photos"));
            div()
                .flex()
                .items_center()
                .gap(r(8.0))
                .child(icon(Icon::Photo, 16.0).text_color(ink))
                .children(words)
                .child(icon(Icon::ChevronDown, 14.0).text_color(ink).with_transformation(turned))
        })
        .chip(!density.is_full())
        .tip("Your newest photos")
        .on(self.picker == Some(Picker::Photos))
        .on_click(move |_, cx| around.go(cx, |wall, _| wall.turn(Picker::Photos)));
        div().relative().flex_none().child(button).child(tells(self.places.chip(Picker::Photos))).into_any_element()
    }

    fn chip(&self, picker: Picker, title: &'static str, value: SharedString, colors: Option<[RGB; 5]>, density: Density) -> AnyElement {
        let is_tight = density == Density::Tight;
        let has_title = !is_tight || ["Any", "Some", "None"].contains(&value.as_ref());
        let has_value = !is_tight || value != "Any";
        let around = self.around.clone();
        let button = plate(title, move |ink, on| {
            let swatch = colors.map(|colors| div().pr(r(8.0)).child(div().w(r(26.0)).h(r(14.0)).child(bands(vec![colors], (4.0, 4.0)))));
            div()
                .flex()
                .items_center()
                .when(has_title, |el| el.child(div().pr(r(8.0)).font_weight(FontWeight::NORMAL).opacity(0.62).child(title)))
                .child(hug("swatch", div().flex().children(swatch)))
                .when(has_value, |el| {
                    let value = line("value", value.clone()).most(118.0);
                    el.child(div().pr(r(8.0)).font_weight(FontWeight::SEMIBOLD).child(value))
                })
                .child(
                    icon(Icon::ChevronDown, 14.0)
                        .text_color(ink)
                        .with_transformation(Transformation::rotate(percentage(0.5 * on.clamp(0.0, 1.0)))),
                )
        })
        .chip(!density.is_full())
        .on(self.picker == Some(picker))
        .on_click(move |_, cx| around.go(cx, |wall, _| wall.turn(picker)));
        div().relative().flex_none().child(button).child(tells(self.places.chip(picker))).into_any_element()
    }

    /// Stands in for the filters while walls are takes on one picture.
    fn like_chip(&self, like: &WallTile, density: Density) -> AnyElement {
        let (around, model, tile) = (self.around.clone(), self.around.model.clone(), like.clone());
        plate("like", move |ink, _| {
            div()
                .flex()
                .items_center()
                .gap(r(10.0))
                .child(div().w(r(46.0)).h(r(30.0)).child(picture("like", &model, tile.recipe.clone(), Detail::Small).radius(7.0).once()))
                .child(div().font_weight(FontWeight::NORMAL).opacity(0.62).child("Like"))
                .child(div().max_w(r(220.0)).truncate().font_weight(FontWeight::SEMIBOLD).child(tile.name.clone()))
                .child(icon(Icon::Xmark, 14.0).text_color(ink))
        })
        .chip(!density.is_full())
        .tip("Back to anything")
        .on_click(move |_, cx| around.go(cx, |wall, _| wall.stop_like()))
        .into_any_element()
    }

    fn wild(&self, density: Density) -> impl IntoElement {
        let around = self.around.clone();
        let row = slider("wild", self.options.wild, 0.0..=1.0).ends("Calm", "Wild").paint(self.paint).standard(0.4).at_once().high(ROW);
        let row = row.on_change(move |wild, phase, _, cx| {
            if phase == Phase::Done {
                around.go(cx, |wall, _| wall.change(|options| options.wild = wild));
            }
        });
        let wide = match density {
            Density::Full => 180.0,
            Density::Close => 150.0,
            _ => 112.0,
        };
        tipped(div().id("wild-control").flex_none().w(px(wide)).child(row), "Calm to wild: how far the settings may go")
    }

    fn arrows(&self) -> impl IntoElement {
        let arrow = |id: &'static str, symbol: Icon, step: isize, is_there: bool, about: &'static str| {
            let around = self.around.clone();
            freshcoat_ui::button(id, "")
                .quiet()
                .icon(symbol)
                .icon_only()
                .tip(about)
                .disabled(!is_there)
                .on_click(move |_, _, cx| around.go(cx, |wall, _| wall.go(step)))
        };
        let [back, forward] = self.history;
        div().flex().flex_none().child(arrow("earlier", Icon::ChevronLeft, -1, back, "Earlier wall (←)")).child(arrow(
            "later",
            Icon::ChevronRight,
            1,
            forward,
            "Later wall (→)",
        ))
    }

    fn shuffle(&self, density: Density) -> impl IntoElement {
        let label = match density {
            Density::Full => "Other finishes",
            _ => "Others",
        };
        let around = self.around.clone();
        plate("shuffle", move |ink, _| {
            div()
                .flex()
                .items_center()
                .gap(r(9.0))
                .child(icon(Icon::Shuffle, 16.0).text_color(ink))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(label))
                .when(density.has_words(), |el| el.child(key_cap("space").on_light()))
        })
        .main()
        .height(ROW)
        .tip("Twelve new pictures (space)")
        .on_click(move |_, cx| {
            around.go(cx, |wall, _| wall.shuffle());
            around.model.update(cx, |model, cx| model.know_tip("shuffle/new", cx));
        })
    }
}

/// The dock at its place, gliding out of the window while a picture fills it.
pub struct DockPlace {
    away: Presence,
}

impl DockPlace {
    pub fn new() -> Self {
        Self { away: Presence::new(false, freshcoat_ui::SNAPPY) }
    }

    pub fn render(
        &mut self,
        is_away: bool,
        around: &Around,
        places: &Places,
        paint: Paint,
        window: &Window,
        cx: &App,
    ) -> Option<AnyElement> {
        self.away.show(is_away);
        let away = self.away.now(window);
        if is_away && !self.away.is_moving() {
            return None;
        }
        let cover = is_away.then(|| div().absolute().inset_0().occlude());
        let own = div().relative().flex_none().occlude().children(dock(around, places, paint, window, cx)).children(cover);
        let row = div().absolute().left_0().right_0().bottom(px(BOTTOM - 140.0 * away)).flex().justify_center();
        Some(row.opacity((1.0 - away).clamp(0.0, 1.0)).child(own).into_any_element())
    }
}

/// Fades in the first time it is drawn under this name.
pub fn entering(window: &mut Window, cx: &mut App, id: impl Into<gpui::ElementId>) -> f32 {
    let seen = window.use_keyed_state(id, cx, |_, _| Presence::entering(FADE));
    seen.update(cx, |seen, _| seen.now(window)).min(1.0)
}

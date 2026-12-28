//! The bottom tray: eight tabs, and the picture as it would be with each option.

use std::rc::Rc;

use freshcoat_kit::{Recipe, Tray};
use freshcoat_model::{Detail, WallpaperModel, picture};
use freshcoat_ui::{
    FADE, Follow, Icon, Item, SNAPPY, StripHandle, Touched, child_id, drag_strip, fg, ground, icon, item, menu, mix, panel, picture_edge,
    sans, theme::SANS, touch, wire, wire_press,
};
use gpui::{
    App, Context, ElementId, Entity, Font, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, TextRun, WeakEntity, Window, div, px,
};

use crate::{
    characters::is_wide,
    editor::{Hand, Selection},
    options::{StudioOption, options},
    page::StudioPage,
    plan::Plan,
};

/// With how often the shapes from files changed.
type Made = (Tray, Recipe, Selection, bool, usize, Rc<Vec<StudioOption>>);

pub struct TrayState {
    pub tray: Tray,
    before: Option<Tray>,
    shown: Follow,
    strip: StripHandle,
    strip_before: StripHandle,
    thumb: Option<[Follow; 2]>,
    /// Option is down: a click adds instead of replacing.
    pub adds: bool,
    made: Option<Made>,
}

const GAP: f32 = 12.0;

/// Fills the tray when a few more points do it, otherwise keeps its size and scrolls.
pub fn tile_width(count: usize, room: f32, height: f32, is_wide: bool) -> f32 {
    let count = count.max(1) as f32;
    let fitting = (room - GAP * (count - 1.0)) / count;
    fitting.max(height * 1.42).min(height * if is_wide { 2.3 } else { 1.72 })
}

impl TrayState {
    pub fn new(tray: Tray) -> Self {
        Self {
            tray,
            before: None,
            shown: Follow::new(1.0, FADE),
            strip: StripHandle::default(),
            strip_before: StripHandle::default(),
            thumb: None,
            adds: false,
            made: None,
        }
    }

    /// Whether it is another one than before.
    pub fn turn(&mut self, tray: Tray) -> bool {
        if tray == self.tray {
            return false;
        }
        self.before = Some(std::mem::replace(&mut self.tray, tray));
        self.strip_before = std::mem::take(&mut self.strip);
        self.shown.snap(0.0);
        self.shown.to(1.0);
        true
    }

    /// Kept while nothing they are made of changes.
    fn options(&mut self, recipe: &Recipe, selection: Selection, changes: usize) -> Rc<Vec<StudioOption>> {
        let (tray, adds) = (self.tray, self.adds);
        let is_it = |made: &&Made| (made.0, made.2, made.3, made.4) == (tray, selection, adds, changes) && made.1 == *recipe;
        if let Some((.., made)) = self.made.as_ref().filter(is_it) {
            return made.clone();
        }
        let made = Rc::new(options(tray, recipe, selection, adds));
        self.made = Some((tray, recipe.clone(), selection, adds, changes, made.clone()));
        made
    }
}

/// The name of a tile. The photo comes before the shapes.
#[derive(Clone)]
enum Tile {
    Photo(Option<Recipe>),
    Option(Rc<Vec<StudioOption>>, usize),
    /// The last one where shapes or effects from files lie.
    Own(Tray),
}

#[derive(IntoElement)]
struct TrayTile {
    tile: Tile,
    page: WeakEntity<StudioPage>,
    model: Entity<WallpaperModel>,
    size: (f32, f32),
    is_pointed: bool,
    /// Of the tray before, on its way out.
    is_gone: bool,
}

impl StudioPage {
    pub(crate) fn tray_panel(&mut self, plan: &Plan, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        // Pressed or let go while another window had the keys.
        self.tray.adds = window.modifiers().alt;
        let tabs = self.tabs(window, cx).into_any_element();
        let shown = self.tray.shown.now(window);
        if shown >= 1.0 {
            self.tray.before = None;
        }
        let editor = self.editor.read(cx);
        let (settled, selection) = (editor.settled().clone(), editor.selection());
        let pointed = editor.ghost().map(|ghost| ghost.id.clone());
        let (now, handle) = (self.tray.options(&settled, selection, self.model.read(cx).shape_changes()), self.tray.strip.clone());
        let (page, model) = (cx.weak_entity(), self.model.clone());
        let room = plan.window.width as f32 - 2.0 * Plan::MARGIN - 32.0;
        let tile = plan.tile;
        let strip = move |tray: Tray, options: Rc<Vec<StudioOption>>, handle: StripHandle, is_gone: bool| {
            let photo = (tray == Tray::Shape).then(|| settled.photo().map(|photo| Recipe::plain(photo.clone())));
            // Behind the photo, or at the end where there are only a few.
            let own = takes_own(tray).then_some(if photo.is_some() { 1 } else { options.len() });
            let count = options.len() + usize::from(photo.is_some()) + usize::from(own.is_some());
            let width = tile_width(count, room, tile, tray == Tray::Ascii);
            let (page, model, pointed) = (page.clone(), model.clone(), pointed.clone());
            let id = SharedString::from(format!("strip-{}{}", tray.title(), if is_gone { "-gone" } else { "" }));
            drag_strip(id).track(&handle).gap(0.0).pad(16.0 - GAP / 2.0).items(count, move |index| {
                let made = match (&photo, index) {
                    (_, at) if own == Some(at) => Tile::Own(tray),
                    (Some(photo), 0) => Tile::Photo(photo.clone()),
                    (Some(_), _) => Tile::Option(options.clone(), index - 2),
                    (None, _) => Tile::Option(options.clone(), index),
                };
                let is_pointed = matches!(&made, Tile::Option(all, at) if pointed.as_ref() == Some(&all[*at].id));
                let tile = TrayTile { tile: made, page: page.clone(), model: model.clone(), size: (width, tile), is_pointed, is_gone };
                // With its half of the gap: near an edge the strip cuts everything beside an item, so also a ring around it.
                div().px(px(GAP / 2.0)).child(tile)
            })
        };
        let before = self.tray.before.map(|tray| {
            let old = Rc::new(options(tray, self.editor.read(cx).settled(), selection, self.tray.adds));
            div().absolute().inset_0().opacity(1.0 - shown).child(strip(tray, old, self.tray.strip_before.clone(), true))
        });
        let row = div().relative().w_full().h(px(plan.tile + 26.0)).children(before);
        panel()
            .studio()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .py(px(16.0))
            .child(div().px(px(16.0)).child(tabs))
            .child(row.child(div().absolute().inset_0().opacity(shown).child(strip(self.tray.tray, now, handle, false))))
    }

    fn tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let widths = Tray::ALL.map(|tray| {
            let run = TextRun {
                len: tray.title().len(),
                font: Font { weight: FontWeight::MEDIUM, ..gpui::font(SANS) },
                color: fg(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            f32::from(window.text_system().layout_line(tray.title(), px(13.0), &[run], None).width).ceil() + 26.0
        });
        let chosen = Tray::ALL.iter().position(|tray| *tray == self.tray.tray).unwrap_or(0);
        let place = [widths[..chosen].iter().map(|width| width + 2.0).sum(), widths[chosen]];
        let thumb = self.tray.thumb.get_or_insert_with(|| place.map(|at| Follow::new(at, SNAPPY)));
        let [left, width] = [0, 1].map(|side| {
            thumb[side].to(place[side]);
            thumb[side].now(window)
        });
        let tabs: Vec<_> = Tray::ALL
            .into_iter()
            .zip(widths)
            .enumerate()
            .map(|(index, (tray, width))| {
                let (own, now) = touch(index, index == chosen, false, window, cx);
                let ink = mix(fg().opacity(0.66 + 0.34 * now.hover), ground(), now.on);
                let words = sans(13.0).font_weight(FontWeight::MEDIUM).whitespace_nowrap().text_color(ink).child(tray.title());
                let el = div().id(index).flex_none().w(px(width)).h(px(32.0)).flex().items_center().justify_center().child(words);
                wire(el, &own, false).on_click(cx.listener(move |own, _, _, cx| own.show_tray(tray, cx)))
            })
            .collect();
        let thumb = div().absolute().top_0().left(px(left)).w(px(width.max(0.0))).h(px(32.0)).rounded(px(10.0)).bg(fg());
        div().relative().flex().gap(px(2.0)).h(px(32.0)).child(thumb).children(tabs)
    }

    /// The click. Made again from the live recipe: the tiles follow it a moment later.
    pub(crate) fn take_option(&mut self, id: &str, cx: &mut Context<Self>) {
        let editor = self.editor.read(cx);
        let made = options(self.tray.tray, editor.recipe(), editor.selection(), self.tray.adds);
        if let Some(option) = made.into_iter().find(|option| option.id == id) {
            self.editor.act(cx, |editor| editor.take(&option));
            if id == "ascii.own" {
                self.settings.wants_characters = true;
            }
        }
        cx.notify();
    }
}

impl RenderOnce for TrayTile {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { tile, page, model, size: (width, height), is_pointed, is_gone } = self;
        let (id, title, is_current) = match &tile {
            Tile::Photo(photo) => ("photo".into(), if photo.is_some() { "Other photo" } else { "Your photo" }.into(), photo.is_some()),
            Tile::Option(all, at) => {
                let option = &all[*at];
                (SharedString::from(option.id.clone()), SharedString::from(option.title.clone()), option.is_current)
            }
            Tile::Own(_) => ("own".into(), "Your own".into(), false),
        };
        let part = |name: &'static str| child_id(&ElementId::Name(id.clone()), name);
        let (own, Touched { hover, press, on, .. }) = touch(part("tile"), is_current || is_pointed, false, window, cx);
        let small = |recipe: &Recipe| picture(part("picture"), &model, recipe.clone(), Detail::Small).radius(RADIUS).once();
        let face = match &tile {
            Tile::Photo(Some(recipe)) => small(recipe).into_any_element(),
            Tile::Photo(None) | Tile::Own(_) => {
                let ground = div().size_full().rounded(px(RADIUS)).bg(fg().opacity(0.06 + 0.06 * hover));
                ground.flex().items_center().justify_center().child(icon(Icon::Plus, 20.0).text_color(fg())).into_any_element()
            }
            Tile::Option(all, at) => match all[*at].specimen() {
                Some(characters) => specimen(characters, width).into_any_element(),
                None => small(&all[*at].recipe).into_any_element(),
            },
        };
        let give = 1.5 * press;
        let face = div().absolute().inset(px(give)).child(face).child(picture_edge(RADIUS, on));
        let weight = if is_current && matches!(tile, Tile::Option(..)) { FontWeight::MEDIUM } else { FontWeight::NORMAL };
        let name = sans(12.5).h(px(18.0)).truncate().font_weight(weight);
        let name = name.text_color(fg().opacity(0.78 + 0.22 * hover.max(f32::from(is_current)))).child(title);
        let el = div()
            .id(part("tile"))
            .w(px(width))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(div().relative().w_full().h(px(height)).child(face))
            .child(name);
        if is_gone {
            return el.into_any_element();
        }
        if let Tile::Own(tray) = tile {
            let el = wire_press(el, &own, false).on_hover(move |inside, _, cx| own.update(cx, |own, cx| own.point(*inside, cx)));
            return menu(part("menu"), move |_| el).items(move |_, _| own_items(tray, &page)).into_any_element();
        }
        let (over, click) = (page.clone(), page);
        let (at, is_photo) = (tile.clone(), matches!(tile, Tile::Photo(_)));
        wire_press(el, &own, false)
            .on_hover({
                move |inside, _, cx| {
                    own.update(cx, |own, cx| own.point(*inside, cx));
                    let Tile::Option(all, at) = &at else { return };
                    over.update(cx, |page, cx| {
                        if *inside {
                            page.editor.act(cx, |editor| editor.point(&all[*at]));
                        } else {
                            page.editor.leave(&all[*at].id, cx);
                        }
                    })
                    .ok();
                }
            })
            .on_click(move |_, _, cx| {
                click.update(cx, |page, cx| if is_photo { page.pick_photo(cx) } else { page.take_option(&id, cx) }).ok();
            })
            .into_any_element()
    }
}

/// Where what somebody made themselves can lie.
fn takes_own(tray: Tray) -> bool {
    matches!(tray, Tray::Shape | Tray::Glass | Tray::Print | Tray::Bend | Tray::Light)
}

fn own_items(tray: Tray, page: &WeakEntity<StudioPage>) -> Vec<Item> {
    let (page, other) = (page.clone(), page.clone());
    let write = item("Write one yourself").icon(Icon::Pencil);
    let agent = item("Let an agent make one…").icon(Icon::Link);
    vec![
        write.on_pick(move |_, cx| _ = page.update(cx, |page, cx| page.begin_own(tray, cx))),
        agent.on_pick(move |_, cx| {
            other.update(cx, |page, cx| page.navigator.clone().update(cx, |navigator, cx| navigator.open_agents(cx))).ok();
        }),
    ]
}

const RADIUS: f32 = freshcoat_ui::look::TILE_RADIUS;

/// A set of characters as a small weave, each row shifted on.
fn specimen(characters: &str, width: f32) -> impl IntoElement + use<> {
    let set: Vec<char> = characters.chars().filter(|c| *c != ' ').collect();
    let wide = set.iter().any(|c| is_wide(&c.to_string()));
    let (family, size) = if wide { ("Hiragino Sans", 14.0) } else { ("Menlo", 15.0) };
    let weight = if wide { FontWeight::SEMIBOLD } else { FontWeight::BOLD };
    let line = move |row: usize| -> SharedString {
        (0..40).filter_map(|at| set.get((at + row * 3) % set.len().max(1))).collect::<String>().into()
    };
    let rows = (0..7).map(move |row| div().h(px(17.0)).whitespace_nowrap().child(line(row)));
    let weave =
        div().absolute().left(px(5.0)).top(px(4.0)).font_family(family).font_weight(weight).text_size(px(size)).line_height(px(17.0));
    let cut = div().w(px(width)).size_full().relative().overflow_hidden().child(weave.children(rows));
    div().size_full().rounded(px(RADIUS)).bg(fg().opacity(0.05)).overflow_hidden().child(cut)
}

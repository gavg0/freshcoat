//! The right panel: everything the selected layer can do, or the shape, the colours and the finish.

use std::{cell::Cell, rc::Rc};

use freshcoat_kit::{Base, Dice, EffectKind, Layer, Param, ParamStyle, PhotoBaseSource, Recipe, ShapeKind, Shuffler};
use freshcoat_model::{PhotoPeek, paint_of};
use freshcoat_ui::{
    FADE, Field, FieldDid, Follow, Icon, Phase, ROW_GAP, dice_row, die, divider, fg, flowing, icon, motion::grow, panel, panel_title, sans,
    scroller, segmented, swatch, text_field, tipped,
};
use gpui::{
    AnyElement, App, AppContext, Context, Div, Entity, InteractiveElement, IntoElement, ParentElement, RenderOnce, ScrollHandle,
    StatefulInteractiveElement, Styled, Subscription, Task, WeakEntity, Window, canvas, div, point, prelude::FluentBuilder, px,
};
use uuid::Uuid;

use crate::{
    characters::{clean, is_enough, ramp},
    colors::{Picking, Target, color_field},
    editor::{Hand, Selection, StudioEditor},
    look::{color, title},
    options::{base_title, characters_of, colored, is_ramp},
    page::StudioPage,
    plan::Plan,
    setting::{Rows, Setting, Style},
};

type Build = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// A part of the panel, drawn as often as a fading edge needs it.
#[derive(IntoElement, Clone)]
pub struct Section(Build);

impl RenderOnce for Section {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        (self.0)(window, cx)
    }
}

pub fn section<E: IntoElement>(build: impl Fn(&mut Window, &mut App) -> E + 'static) -> Section {
    Section(Rc::new(move |window, cx| build(window, cx).into_any_element()))
}

/// From the panel's sides to its rows. Their corners and the panel's have one middle then.
pub const SIDE: f32 = 11.0;

/// With the panel's air around it and the same between its parts.
pub fn part(gap: f32) -> Div {
    div().p(px(SIDE)).flex().flex_col().gap(px(gap))
}

/// The sliders together, and the choices under them.
fn in_order(params: &[Param]) -> impl Iterator<Item = &Param> {
    let is_choice = |param: &&Param| matches!(param.style, ParamStyle::Choice(_));
    params.iter().filter(move |param| !is_choice(param)).chain(params.iter().filter(is_choice))
}

/// Settings one under the other.
pub fn rows(all: impl IntoIterator<Item = Section>) -> Div {
    div().flex().flex_col().gap(px(ROW_GAP)).children(all)
}

/// Words over the rows of a part begin where the words on the rows do.
pub fn head(words: impl IntoElement) -> Div {
    div().px(px(SIDE)).pt(px(4.0)).child(words)
}

struct Characters {
    layer: Uuid,
    field: Entity<Field>,
    _heard: Subscription,
}

/// The two fields of the selected words.
pub struct Words {
    pub layer: Uuid,
    pub words: Entity<Field>,
    pub caption: Entity<Field>,
    pub _heard: [Subscription; 2],
}

pub struct Crop {
    pub of: (PhotoBaseSource, i64),
    pub peek: Option<PhotoPeek>,
    pub _loading: Task<()>,
}

/// Where a picker that opens ends in this frame, and where it will.
type Ends = Rc<Cell<Option<[f32; 2]>>>;

#[derive(Default)]
pub struct SettingsState {
    shown: Option<Follow>,
    scroll: ScrollHandle,
    /// The colour that is open, and the ones that were: a picker stays while it closes.
    pub open: Option<Target>,
    pub pickings: Vec<Picking>,
    /// The panel goes along with that picker until the whole of it is seen.
    reveals: Option<(Target, Ends)>,
    characters: Option<Characters>,
    by_weight: bool,
    /// The cursor goes there once the field is made.
    pub wants_characters: bool,
    pub words: Option<Words>,
    pub crop: Option<Crop>,
    rows: Rows,
}

impl SettingsState {
    /// Something else is selected.
    pub fn turn(&mut self) {
        let mut shown = Follow::new(0.0, FADE);
        shown.to(1.0);
        self.shown = Some(shown);
        (self.open, self.reveals) = (None, None);
        self.pickings.clear();
        self.scroll = ScrollHandle::new();
    }

    /// Scrolls so far that a picker on its way open ends inside the panel, which gets `most` high.
    fn reveal(&mut self, most: f32, window: &Window) {
        let Some((_, ends)) = &self.reveals else { return };
        window.request_animation_frame();
        let Some([now, last]) = ends.take() else { return };
        let (room, at) = (self.scroll.bounds(), -f32::from(self.scroll.offset().y));
        let content = f32::from(room.size.height) + f32::from(self.scroll.max_offset().y);
        let to = scrolled(at, now - f32::from(room.top()), content, most);
        self.scroll.set_offset(point(px(0.0), px(-to)));
        if (last - now).abs() < 0.5 && (to - at).abs() < 0.5 {
            self.reveals = None;
        }
    }

    /// Fields that belong to what is selected now, holding what it has.
    pub fn sync(&mut self, editor: &Entity<StudioEditor>, window: &mut Window, cx: &mut Context<StudioPage>) {
        let own = editor.read(cx);
        let layer = own.layer().cloned();
        let now: Vec<_> = self.pickings.iter().map(|picking| picking.target.read(own)).collect();
        for (picking, now) in self.pickings.iter_mut().zip(now) {
            if let Some(now) = now {
                picking.follow(now, cx);
            }
        }
        match layer.as_ref().filter(|layer| layer.kind == EffectKind::Ascii) {
            Some(layer) => self.sync_characters(layer, window, cx),
            None => (self.characters, self.wants_characters) = (None, false),
        }
        self.sync_words(layer.as_ref(), window, cx);
    }

    fn sync_characters(&mut self, layer: &Layer, window: &mut Window, cx: &mut Context<StudioPage>) {
        let shown = clean(characters_of(layer));
        if self.characters.as_ref().is_none_or(|own| own.layer != layer.id) {
            let field = cx.new(|cx| Field::new(shown.clone(), window, cx).placeholder("Characters", cx).mono(14.0));
            let heard = cx.subscribe(&field, |own, field, did, cx| {
                match did {
                    FieldDid::Change(text) => {
                        field.update(cx, |field, cx| field.set_wrong(!is_enough(text), cx));
                        own.set_characters(text, true, cx);
                    }
                    // What isn't enough was never taken: the field goes back to what the layer has.
                    FieldDid::Done(_) | FieldDid::Cancel => {
                        field.update(cx, |field, cx| field.set_wrong(false, cx));
                        own.editor.act(cx, StudioEditor::rest);
                    }
                }
                cx.notify();
            });
            self.characters = Some(Characters { layer: layer.id, field, _heard: heard });
        }
        let Some(own) = &self.characters else { return };
        own.field.update(cx, |field, cx| field.show(shown, cx));
        if std::mem::take(&mut self.wants_characters) {
            own.field.update(cx, |field, cx| field.take(window, cx));
        }
    }
}

impl StudioPage {
    pub(crate) fn settings_panel(&mut self, plan: &Plan, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let shown = self.settings.shown.as_mut().map_or(1.0, |shown| shown.now(window));
        let layer = self.editor.read(cx).layer().cloned();
        let is_text = layer.as_ref().is_some_and(|layer| layer.kind == EffectKind::Text);
        self.dress_rows(window, cx);
        let mut parts = match &layer {
            Some(layer) if is_text => self.text_sections(layer, plan, cx),
            Some(layer) => self.effect_sections(layer, cx),
            None => self.base_sections(plan, cx),
        };
        if !is_text {
            let tiles = self.screens("screens", self.looks_at.clone(), plan.panel - 2.0 * SIDE, 58.0, 0.0, cx);
            parts.push(section(move |_, _| part(10.0).child(head(panel_title("On your screens"))).child(tiles.clone())));
        }
        self.settings.reveal(plan.most(), window);
        let selection = match &layer {
            Some(layer) => layer.id.to_string(),
            None => "base".into(),
        };
        let count = parts.len();
        let list = scroller(gpui::SharedString::from(selection)).track(&self.settings.scroll).w_full().items(count, move |index| {
            div().w_full().children((index > 0).then(divider)).child(div().opacity(shown).child(parts[index].clone()))
        });
        let most = plan.most();
        let content = grow("settings", div().w_full().max_h(px(most)).flex().flex_col().child(list));
        // Clipped inside: the panel's own shadow lies around it.
        panel().studio().w_full().child(div().w_full().overflow_hidden().child(content))
    }

    /// The rows fill with the picture that is seen, and its colours flow over into the next one's.
    fn dress_rows(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.editor.read(cx);
        let recipe = editor.shown().clone();
        let has_words = editor.text_on_picture().is_some();
        let photo = recipe.photo().and_then(|photo| self.peek(photo, cx)).map(|peek| peek.colors);
        let is_pulled = self.settings.pickings.iter().any(|picking| picking.is_pulled);
        let paint = flowing("paint", paint_of(&recipe, photo), is_pulled, window, cx);
        self.settings.rows = Rows { paint, arrows: (!has_words).then(|| self.focus.clone()) };
    }

    /// Its slider writes one step for a whole drag.
    pub(crate) fn dial(&self, id: String, setting: Setting, value: f32, write: impl Fn(&mut StudioEditor, &str, f32) + 'static) -> Section {
        let (editor, write, rows) = (self.editor.clone(), Rc::new(write), self.settings.rows.clone());
        section(move |_, _| {
            let (editor, write, key) = (editor.clone(), write.clone(), id.clone());
            setting.control(gpui::SharedString::from(id.clone()), value, &rows, move |value, phase, _, cx| {
                editor.act(cx, |editor| {
                    write(editor, &key, value);
                    if phase == Phase::Done {
                        editor.rest();
                    }
                })
            })
        })
    }

    // An effect

    fn effect_sections(&self, layer: &Layer, cx: &Context<Self>) -> Vec<Section> {
        let id = layer.id;
        let dial = |param: &Param| {
            let name = param.id;
            self.dial(format!("{id}.{name}"), param.into(), layer.value(param), move |editor, key, value| {
                editor.change_layer(id, Some(key), |layer| _ = layer.values.insert(name.to_owned(), value));
            })
        };
        let dials: Vec<Section> = in_order(layer.kind.params()).map(dial).collect();
        let characters = self.characters_section(layer, cx);
        let heading = self.heading(layer.kind.title().to_owned(), (dials.len() > 1).then_some(Selection::Layer(id)));
        let mut parts =
            vec![section(move |_, _| part(10.0).child(heading.clone()).children(characters.clone()).child(rows(dials.iter().cloned())))];
        parts.extend(layer.kind.own().map(|own| self.own_section(own, cx)));
        if layer.kind != EffectKind::Ascii {
            let grain = self.grain(cx);
            parts.push(section(move |_, _| part(0.0).child(grain.clone())));
        }
        parts
    }

    /// The characters of the selected ASCII layer: type your own, or let Freshcoat put them in order.
    fn characters_section(&self, layer: &Layer, cx: &Context<Self>) -> Option<Section> {
        let field = self.settings.characters.as_ref()?.field.clone();
        let is_own = !is_ramp(characters_of(layer));
        let (by_weight, page) = (self.settings.by_weight, cx.weak_entity());
        Some(section(move |_, cx| {
            let is_wrong = !is_enough(&field.read(cx).text(cx));
            let page = page.clone();
            let order = segmented("order", ["As typed", "Thin to heavy"], usize::from(by_weight), move |index, _, cx| {
                page.update(cx, |page, cx| page.set_order(index == 1, cx)).ok();
            });
            let below = if is_wrong {
                sans(12.0)
                    .h(px(38.0))
                    .flex()
                    .items_center()
                    .text_color(fg().opacity(0.8))
                    .child("At least two characters")
                    .into_any_element()
            } else {
                // Freshcoat's own sets are in order already.
                order.fills().into_any_element()
            };
            div().child(text_field(&field)).child(grow("below", div().pt(px(ROW_GAP)).child(below)).shown(is_wrong || is_own))
        }))
    }

    fn set_characters(&mut self, text: &str, is_typing: bool, cx: &mut Context<Self>) {
        let Some(layer) = self.settings.characters.as_ref().map(|own| own.layer).filter(|_| is_enough(text)) else { return };
        let (made, key) = (ramp(text, self.settings.by_weight), format!("characters.{layer}"));
        self.editor.act(cx, |editor| editor.change_layer(layer, is_typing.then_some(key.as_str()), |layer| layer.characters = Some(made)));
    }

    fn set_order(&mut self, by_weight: bool, cx: &mut Context<Self>) {
        if self.settings.by_weight != by_weight
            && let Some(field) = self.settings.characters.as_ref().map(|own| own.field.clone())
        {
            self.settings.by_weight = by_weight;
            let text = field.read(cx).text(cx);
            self.set_characters(&text, false, cx);
            cx.notify();
        }
    }

    // The base

    fn base_sections(&mut self, plan: &Plan, cx: &mut Context<Self>) -> Vec<Section> {
        let recipe = self.editor.read(cx).recipe().clone();
        let name = base_title(&recipe, self.photo_name(cx).as_deref());
        let (mut crop, mut dials): (Option<Section>, Vec<Section>) = (None, Vec::new());
        match &recipe.base {
            Base::Shape(kind, values) => {
                for param in in_order(kind.params()) {
                    let (id, value) = (param.id, values.get(param.id).copied().unwrap_or(param.standard));
                    dials.push(self.dial(format!("base.{id}"), param.into(), value, move |editor, key, value| {
                        editor.drag(key, |recipe| {
                            if let Base::Shape(_, values) = &mut recipe.base {
                                values.insert(id.to_owned(), value);
                            }
                        })
                    }));
                }
                dials.push(self.pattern(&recipe));
            }
            Base::Photo(photo) => (crop, dials) = self.crop_sections(photo, plan, cx),
        }
        let vignette = Setting::new("vignette", "Vignette", 0.0..=1.0, 0.25, Style::Percent);
        let finish = [self.grain(cx), self.whole(vignette, recipe.vignette, |recipe| &mut recipe.vignette)];
        let own = recipe.shape().and_then(ShapeKind::own);
        let about = own.map(|own| self.own_section(own, cx));
        let is_gone = own.is_some_and(|own| !own.is_here());
        let has_several = recipe.shape().is_some_and(|shape| shape.params().len() > 1);
        let heading = self.heading(name, (has_several && !is_gone).then_some(Selection::Base));
        let mut parts = vec![
            section(move |_, _| {
                let part = part(10.0).child(heading.clone()).children(crop.clone());
                part.when(!is_gone, |el| el.child(rows(dials.iter().cloned())))
            }),
            self.colors_section(&recipe, cx),
            section(move |_, _| part(0.0).child(rows(finish.iter().cloned()))),
        ];
        let place = if is_gone { 1 } else { parts.len() };
        if let Some(about) = about {
            parts.insert(place, about);
        }
        parts
    }

    /// Every roll is a step of its own.
    fn pattern(&self, recipe: &Recipe) -> Section {
        let (editor, pattern) = (self.editor.clone(), recipe.pattern());
        section(move |_, _| {
            let (rolls, types) = (editor.clone(), editor.clone());
            let row = dice_row(
                "pattern",
                "Pattern",
                pattern,
                move |_, cx| rolls.act(cx, |editor| editor.change(|recipe| *recipe = Shuffler::new_pattern(recipe, &mut Dice::fresh()))),
                move |next, _, cx| types.act(cx, |editor| editor.change(|recipe| *recipe = recipe.clone().with_pattern(next))),
            );
            row.tip("Another pattern")
        })
    }

    /// What the rows under it belong to. With `throws` there is a die beside it for all of them, within what looks good.
    fn heading(&self, name: String, throws: Option<Selection>) -> Section {
        let editor = self.editor.clone();
        section(move |_, _| {
            let die = throws.map(|part| {
                let editor = editor.clone();
                let layer = if let Selection::Layer(id) = part { Some(id) } else { None };
                let die = die("throw", move |_, cx| {
                    editor.act(cx, |editor| {
                        editor.change(|recipe| *recipe = Shuffler::new_settings(recipe, layer, &mut Dice::fresh()));
                    })
                });
                // Its drawing ends where the values do.
                div().my(px(-3.0)).mr(px(-6.5)).child(die.tip("Throw all of these"))
            });
            let name = div().flex_1().min_w_0().child(title(name.clone()));
            head(div().flex().items_center().child(name).children(die))
        })
    }

    fn grain(&self, cx: &App) -> Section {
        let grain = self.editor.read(cx).recipe().grain;
        self.whole(Setting::new("grain", "Grain", 0.0..=0.6, 0.1, Style::Percent), grain, |recipe| &mut recipe.grain)
    }

    fn whole(&self, setting: Setting, value: f32, place: fn(&mut Recipe) -> &mut f32) -> Section {
        self.dial(setting.id.to_owned(), setting, value, move |editor, key, value| editor.drag(key, |recipe| *place(recipe) = value))
    }

    fn colors_section(&self, recipe: &Recipe, cx: &Context<Self>) -> Section {
        let (page, editor, colors) = (cx.weak_entity(), self.editor.clone(), recipe.colors);
        let open = self.settings.open;
        section(move |window, cx| {
            let editor = editor.clone();
            let turn = div()
                .id("turn")
                .w(px(26.0))
                .h(px(20.0))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(Icon::ArrowLeftRight, 15.0).text_color(fg()));
            let turn = tipped(turn, "Turn the order round").on_click(move |_, _, cx| {
                editor.act(cx, |editor| {
                    editor.change(|recipe| {
                        let mut colors = recipe.colors;
                        colors.reverse();
                        *recipe = colored(recipe, colors);
                    })
                })
            });
            let slots = colors.into_iter().enumerate().map(|(index, slot)| {
                let page = page.clone();
                swatch(("slot", index), color(slot)).wide().on(open == Some(Target::Slot(index))).on_click(move |_, window, cx| {
                    page.update(cx, |page, cx| page.toggle_color(Target::Slot(index), window, cx)).ok();
                })
            });
            div()
                .p(px(SIDE))
                .child(head(
                    div().pb(px(9.0)).flex().items_center().justify_between().child(panel_title("Colours")).child(turn.mr(px(-5.5))),
                ))
                .child(div().flex().gap(px(7.0)).children(slots))
                .child(picker(Target::Slot(0), &page, window, cx))
        })
    }

    /// Opens a colour under its swatch, or closes the one that is open.
    pub(crate) fn toggle_color(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        let own = &mut self.settings;
        let is_open = own.open == Some(target);
        let has_picker = own.open.is_some_and(|open| open.shares_picker(target));
        own.open = (!is_open).then_some(target);
        if !has_picker {
            own.reveals = own.open.map(|target| (target, Ends::default()));
        }
        if !own.pickings.iter().any(|picking| picking.target == target)
            && let Some(now) = target.read(self.editor.read(cx))
        {
            own.pickings.retain(|picking| !picking.target.shares_picker(target));
            own.pickings.push(Picking::new(target, now, window, cx));
        }
        cx.notify();
    }
}

/// The panel fades out this far from its edge while it goes on.
const EDGE: f32 = freshcoat_ui::fade::REACH + 4.0;

/// How far a list `content` high is scrolled so that what ends at `end` below its upper edge is seen clear of the fade. It
/// never goes back.
pub(crate) fn scrolled(at: f32, end: f32, content: f32, most: f32) -> f32 {
    let room = content.min(most);
    at.max((at + end + EDGE - room).min(content - room))
}

/// The open colour of a row, and nothing while none is.
pub fn picker(of: Target, page: &WeakEntity<StudioPage>, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let Some(own) = page.upgrade() else { return div().into_any_element() };
    // It is drawn after the page is, so the page can be read here.
    let settings = &own.read(cx).settings;
    let is_open = settings.open.is_some_and(|open| open.shares_picker(of));
    let ends = settings.reveals.as_ref().filter(|(target, _)| target.shares_picker(of)).map(|(_, ends)| ends.clone());
    let pickings = own.update(cx, |own, _| std::mem::take(&mut own.settings.pickings));
    let field = pickings.iter().find(|picking| picking.target.shares_picker(of)).map(|picking| color_field(picking, page, window, cx));
    own.update(cx, |own, _| own.settings.pickings = pickings);
    let ends = ends.map(|ends| {
        let whole = Rc::new(Cell::new(0.0));
        let tells = whole.clone();
        let inside = canvas(move |bounds, _, _| tells.set(f32::from(bounds.bottom())), |_, _, _, _| ()).absolute().inset_0();
        let outside = canvas(move |bounds, _, _| ends.set(Some([f32::from(bounds.bottom()), whole.get()])), |_, _, _, _| ());
        (inside, outside.absolute().inset_0())
    });
    let (inside, outside) = ends.unzip();
    let content = div().relative().pt(px(14.0)).children(field).children(inside);
    let id = ("picker", usize::from(of == Target::Sheet));
    div().relative().child(grow(id, content).shown(is_open)).children(outside).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{EDGE, scrolled};

    #[test]
    fn a_list_scrolls_until_the_open_colour_is_seen() {
        assert_eq!(scrolled(0.0, 300.0, 500.0, 600.0), 0.0, "all of it is seen");
        assert_eq!(scrolled(0.0, 700.0, 700.0, 600.0), 100.0, "it is the last thing of the list");
        assert_eq!(scrolled(40.0, 600.0, 900.0, 600.0), 40.0 + EDGE, "something is under it");
        assert_eq!(scrolled(90.0, 200.0, 900.0, 600.0), 90.0, "it is seen already");
    }
}

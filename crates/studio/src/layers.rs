//! The left panel: what the picture is called, its layers from top to bottom, and a dice for each part of it.

use std::collections::HashMap;

use freshcoat_kit::{Base, Dice, EffectKind, Layer, PhotoBaseSource, Recipe, Shuffler};
use freshcoat_model::tip_on;
use freshcoat_ui::{
    Field, FieldDid, Follow, Icon, Many, Presence, SNAPPY, button, divider, fg, icon, look, motion::grow, panel, panel_title, poster,
    poster::poster_family, scroller, text_field, tipped,
};
use gpui::{
    AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::FluentBuilder, px,
};
use uuid::Uuid;

use crate::{
    editor::{Hand, Selection, StudioEditor},
    hand::What,
    layer_row::{LayerRow, RowLook, RowState},
    look::turning,
    options::{Role, base_title, colored, note},
    page::StudioPage,
    plan::Plan,
};

/// A row and the hairline of air under it.
const ROW: f32 = 57.0;

pub struct LayersState {
    /// Where each row is, and how much of it.
    places: Many<SharedString>,
    seen: Many<SharedString>,
    /// Rows that fade away where they were.
    gone: HashMap<SharedString, (RowLook, f32)>,
    rows: Vec<RowLook>,
    height: Option<Follow>,
    scroll: ScrollHandle,
    /// The row in hand, until it is in its place.
    taken: Option<SharedString>,
    redo: Presence,
    /// The name while it is being typed.
    name: Option<(Entity<Field>, Subscription)>,
}

impl Default for LayersState {
    fn default() -> Self {
        Self {
            places: Many::new(SNAPPY),
            seen: Many::new(SNAPPY),
            gone: HashMap::new(),
            rows: Vec::new(),
            height: None,
            scroll: ScrollHandle::new(),
            taken: None,
            redo: Presence::new(false, freshcoat_ui::FADE),
            name: None,
        }
    }
}

/// The picture as it is after `count` layers.
pub fn stage_of(recipe: &Recipe, count: usize) -> Recipe {
    match (&recipe.base, count) {
        (Base::Photo(photo), 0) => Recipe::plain(photo.clone()),
        _ => Recipe { layers: recipe.layers.iter().take(count).cloned().collect(), ..recipe.clone() },
    }
}

fn thumb(layer: &Layer, recipe: &Recipe) -> Option<Recipe> {
    if layer.kind == EffectKind::Text {
        return None;
    }
    let index = recipe.layers.iter().position(|other| other.id == layer.id);
    Some(index.map_or_else(|| recipe.clone(), |index| stage_of(recipe, index + 1)))
}

/// Top to bottom, with what is pointed at where the click would put it.
pub fn rows(editor: &StudioEditor, photo: Option<&str>) -> Vec<RowLook> {
    let (ghost, recipe) = (editor.ghost(), editor.recipe());
    let shown = editor.shown();
    let mut out: Vec<RowLook> = Vec::new();
    for layer in shown.layers.iter().rev() {
        let real = recipe.layers.iter().find(|real| real.id == layer.id);
        let layout = |layer: &Layer| layer.text.as_ref().map(|text| text.layout);
        let is_real =
            real.is_some_and(|real| real.kind == layer.kind && real.characters == layer.characters && layout(real) == layout(layer));
        let title = SharedString::from(layer.kind.title());
        out.push(match ghost.filter(|_| !is_real) {
            Some(option) => RowLook {
                key: if real.is_some() { layer.id.to_string().into() } else { "ghost".into() },
                id: None,
                title: if layer.kind == EffectKind::Text { option.title.clone().into() } else { title },
                note: match &option.role {
                    Role::Replace(old) => format!("instead of {old}").into(),
                    _ => "click to add".into(),
                },
                state: RowState::Ghost,
                thumb: thumb(layer, &option.recipe),
                is_on: true,
            },
            None => RowLook {
                key: layer.id.to_string().into(),
                id: Some(layer.id),
                title,
                note: if layer.is_on { note(layer, recipe).into() } else { "hidden".into() },
                state: if editor.selection() == Selection::Layer(layer.id) { RowState::Selected } else { RowState::Plain },
                thumb: thumb(layer, editor.settled()),
                is_on: layer.is_on,
            },
        });
    }
    let ghost = ghost.filter(|option| option.role == Role::Base);
    let base = ghost.map_or(editor.settled(), |option| &option.recipe);
    let what = match editor.photo() {
        None => "the shape",
        Some(PhotoBaseSource::Mac(_)) => "from macOS",
        Some(PhotoBaseSource::File(_)) => "your photo",
    };
    out.push(RowLook {
        key: "base".into(),
        id: None,
        title: base_title(base, photo).into(),
        note: if ghost.is_some() { "click to use it" } else { what }.into(),
        state: match (ghost, editor.selection()) {
            (Some(_), _) => RowState::Ghost,
            (None, Selection::Base) => RowState::Selected,
            _ => RowState::Plain,
        },
        thumb: Some(stage_of(base, 0)),
        is_on: true,
    });
    out
}

impl StudioPage {
    pub(crate) fn layers_panel(&mut self, plan: &Plan, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let is_shape = self.editor.read(cx).recipe().photo().is_none();
        // The name above and the dice below, which have a second row for a shape.
        let rest = 62.0 + 97.0 + if is_shape { look::SMALL_BUTTON + 7.0 } else { 0.0 };
        let header = self.header(plan.panel, window, cx).into_any_element();
        let stack = self.stack((plan.most() - rest).max(2.0 * ROW), window, cx);
        let has_layers = !self.editor.read(cx).recipe().layers.is_empty();
        let stack = tip_on("studio/layers", (&self.model, &self.navigator), stack).shown(has_layers && self.is_calm());
        panel()
            .studio()
            .w_full()
            .flex()
            .flex_col()
            .child(div().p(px(16.0)).pb(px(13.0)).child(header))
            .child(div().px(px(8.0)).pb(px(8.0)).child(stack))
            .child(divider())
            .child(self.dice(is_shape))
    }

    // The name

    fn header(&mut self, width: f32, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (name, can_undo, can_redo) = {
            let editor = self.editor.read(cx);
            (SharedString::from(editor.name().to_owned()), editor.can_undo(), editor.can_redo())
        };
        self.layers.redo.show(can_redo);
        let redo = self.layers.redo.now(window);
        let beside = look::SMALL_BUTTON + 6.0;
        let room = width - 32.0 - beside * (1.0 + redo);
        let title = match &self.layers.name {
            Some((field, _)) => text_field(field).into_any_element(),
            None => {
                let words = turning("name", name, move |name| {
                    // A long name takes two lines: squeezed into one it can't be read.
                    if name.chars().count() > 18 {
                        let words = div().font_family(poster_family(84.0)).font_weight(FontWeight::BLACK).text_size(px(17.0));
                        return words.line_height(px(18.0)).line_clamp(2).child(name).into_any_element();
                    }
                    poster(name, 26.0, poster::WIDTH).fit(room).into_any_element()
                });
                let el = div().id("rename").min_h(px(32.0)).flex().items_center().child(words);
                tipped(el, "Rename").on_click(cx.listener(Self::rename)).into_any_element()
            }
        };
        let act = |change: fn(&mut StudioEditor)| {
            let (editor, model) = (self.editor.clone(), self.model.clone());
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| {
                editor.act(cx, change);
                model.update(cx, |model, cx| model.know_tip("studio/undo", cx));
            }
        };
        let small = |id: &'static str, label: &'static str, symbol: Icon| button(id, label).small().icon(symbol).icon_only();
        let undo = small("undo", "Undo", Icon::Undo).disabled(!can_undo).on_click(act(StudioEditor::undo));
        let undo = tip_on("studio/undo", (&self.model, &self.navigator), undo).shown(self.is_calm());
        let again = small("redo", "Redo", Icon::Redo).disabled(!can_redo).on_click(act(StudioEditor::redo));
        div()
            .flex()
            .items_center()
            .child(div().w(px(room)).flex_none().min_h(px(32.0)).flex().items_center().child(div().w_full().child(title)))
            .child(div().pl(px(6.0)).child(undo))
            .when(redo > 0.0, |el| {
                let again = div().absolute().top_0().right_0().child(again);
                el.child(div().relative().flex_none().h(px(look::SMALL_BUTTON)).w(px(beside * redo)).opacity(redo).child(again))
            })
    }

    fn rename(&mut self, _: &gpui::ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.editor.read(cx).name().to_owned();
        let field = cx.new(|cx| Field::new(name, window, cx).placeholder("Name", cx).poster(22.0, 76.0));
        let heard = cx.subscribe(&field, |own, _, did, cx| {
            if let FieldDid::Done(text) = did {
                own.editor.act(cx, |editor| editor.rename(text));
            }
            if !matches!(did, FieldDid::Change(_)) {
                own.layers.name = None;
                cx.notify();
            }
        });
        field.update(cx, |field, cx| field.take(window, cx));
        self.layers.name = Some((field, heard));
        cx.notify();
    }

    // The stack

    fn stack(&mut self, most: f32, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let rows = rows(self.editor.read(cx), self.photo_name(cx).as_deref());
        let lifted = self.held.as_ref().filter(|held| held.is_on).and_then(|held| match held.what {
            What::Row { id, start, travel } => Some((SharedString::from(id.to_string()), start as f32 * ROW + travel)),
            _ => None,
        });
        let own = &mut self.layers;
        let keys: Vec<SharedString> = rows.iter().map(|row| row.key.clone()).collect();
        let is_new = own.rows.is_empty();
        for (index, row) in std::mem::take(&mut own.rows).into_iter().enumerate() {
            if !keys.contains(&row.key) {
                let at = own.places.at(&row.key).unwrap_or(index as f32 * ROW);
                own.gone.insert(row.key.clone(), (row, at));
            }
        }
        for (index, key) in keys.iter().enumerate() {
            own.gone.remove(key);
            let at = index as f32 * ROW;
            match &lifted {
                // The row follows the hand while the others already stand in their new order.
                Some((held, place)) if held == key => own.places.snap(key.clone(), *place),
                _ => own.places.enter(key.clone(), if is_new { at } else { at + 8.0 }, at),
            }
            own.seen.enter(key.clone(), f32::from(is_new), 1.0);
        }
        own.places.leave_others(&keys, 0.0);
        own.seen.leave_others(&keys, 0.0);
        let shifts: Vec<(f32, f32)> = keys
            .iter()
            .enumerate()
            .map(|(index, key)| {
                let at = own.places.now(key, window).unwrap_or(0.0) - index as f32 * ROW;
                (at, own.seen.now(key, window).unwrap_or(1.0).clamp(0.0, 1.0))
            })
            .collect();
        let seen = &mut own.seen;
        let mut ghosts = Vec::new();
        own.gone.retain(|key, (look, at)| {
            let Some(much) = seen.now(key, window) else { return false };
            ghosts.push((look.clone(), *at, much.clamp(0.0, 1.0)));
            true
        });
        own.rows.clone_from(&rows);
        let wanted = (rows.len() as f32 * ROW - 1.0).min(most);
        let height = own.height.get_or_insert_with(|| Follow::new(wanted, SNAPPY));
        height.to(wanted);
        let height = height.now(window).max(0.0);

        let (page, model, last) = (cx.weak_entity(), self.model.clone(), rows.len() - 1);
        let is_held = lifted.is_some();
        self.layers.taken = lifted.map(|(key, _)| key).or(self.layers.taken.take());
        let place = self.layers.taken.as_ref().and_then(|taken| keys.iter().position(|key| key == taken));
        // On its way home it still lies over the others.
        let place = place.filter(|at| is_held || shifts[*at].0.abs() > 0.5);
        if place.is_none() {
            self.layers.taken = None;
        }
        let row = move |index: usize, lifted: f32| LayerRow {
            look: rows[index].clone(),
            page: page.clone(),
            model: model.clone(),
            lifted,
            is_gone: false,
        };
        let at = |shift: f32| div().absolute().left_0().right_0().top(px(shift)).h(px(ROW - 1.0));
        // Over all the others, and not in the list: that only draws the rows in sight.
        let scrolled = f32::from(self.layers.scroll.offset().y);
        let in_hand = place.map(|held| {
            let lifted = if is_held { 1.0 } else { (shifts[held].0.abs() / ROW).min(1.0) };
            at(shifts[held].0 + held as f32 * ROW + scrolled).child(row(held, lifted))
        });
        let in_hand = in_hand.map(|row| div().absolute().inset_0().overflow_hidden().child(row));
        let (page, model) = (cx.weak_entity(), self.model.clone());
        let list = scroller("stack").track(&self.layers.scroll).w_full().h(px(height)).gap(1.0).items(last + 1, move |index| {
            div()
                .relative()
                .w_full()
                .h(px(ROW - 1.0))
                .when(index == 0, |el| {
                    el.children(ghosts.iter().map(|(look, place, much)| {
                        let row = LayerRow { look: look.clone(), page: page.clone(), model: model.clone(), lifted: 0.0, is_gone: true };
                        at(*place).opacity(*much).child(row)
                    }))
                })
                .when(place != Some(index), |el| el.child(at(shifts[index].0).opacity(shifts[index].1).child(row(index, 0.0))))
        });
        div().relative().w_full().child(list).children(in_hand)
    }

    /// How far the row has come, which stays within the stack. The others make room as it passes them.
    pub(crate) fn reorder(&mut self, id: Uuid, start: usize, way: f32, cx: &mut Context<Self>) -> f32 {
        let (last, now) = {
            let editor = self.editor.read(cx);
            (editor.recipe().layers.len().saturating_sub(1), editor.row(id))
        };
        let travel = way.clamp(-(start as f32) * ROW, last.saturating_sub(start) as f32 * ROW);
        let row = (start as f32 + travel / ROW).round() as usize;
        if row != now {
            self.editor.act(cx, |editor| editor.move_to(id, row));
        }
        travel
    }

    // The dice

    fn dice(&self, is_shape: bool) -> impl IntoElement + use<> {
        let die = |label: &'static str, roll: fn(&Recipe, &mut Dice) -> Recipe| {
            let editor = self.editor.clone();
            button(label, label).small().wide().on_click(move |_, _, cx| {
                editor.act(cx, |editor| {
                    let next = roll(editor.recipe(), &mut Dice::fresh());
                    editor.change(|recipe| *recipe = next);
                })
            })
        };
        let row = || div().flex().gap(px(7.0));
        let pair = |one, other| row().child(div().flex_1().child(one)).child(div().flex_1().child(other));
        let shapes = pair(
            die("Form", Shuffler::new_form).tip("Keeps the shape and changes how it looks"),
            die("Other shape", Shuffler::new_shape).tip("Swaps it for a different shape"),
        );
        let others = pair(
            die("Colours", |recipe, dice| colored(recipe, Shuffler::new_colors(recipe, dice).colors)),
            die("Effects", Shuffler::new_effects),
        );
        div()
            .p(px(16.0))
            .flex()
            .flex_col()
            .child(
                div()
                    .pb(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(9.0))
                    .child(icon(Icon::Shuffle, 16.0).text_color(fg()))
                    .child(panel_title("Shuffle only")),
            )
            .child(grow("shapes", shapes.pb(px(7.0))).shown(is_shape))
            .child(others)
    }
}

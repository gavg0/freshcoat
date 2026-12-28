use freshcoat_kit::Recipe;
use freshcoat_model::{Detail, WallpaperModel, picture};
use freshcoat_ui::{FADE, Icon, child_id, context_menu, fg, icon, item, line_item, poster, sans, theme, tipped, touch, wire};
use gpui::{
    App, ElementId, Entity, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, WeakEntity, Window, div, prelude::FluentBuilder, px,
};
use uuid::Uuid;

use crate::{
    editor::{Hand, Selection, StudioEditor},
    hand::What,
    look::{eased, quiet, turning},
    page::StudioPage,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowState {
    Plain,
    Selected,
    /// Not there yet: what the pointer is on in the tray.
    Ghost,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RowLook {
    pub key: SharedString,
    /// None for the shape at the bottom, and for what isn't there yet.
    pub id: Option<Uuid>,
    pub title: SharedString,
    pub note: SharedString,
    pub state: RowState,
    /// None: words, which get an "Aa".
    pub thumb: Option<Recipe>,
    pub is_on: bool,
}

#[derive(IntoElement)]
pub struct LayerRow {
    pub look: RowLook,
    pub page: WeakEntity<StudioPage>,
    pub model: Entity<WallpaperModel>,
    /// 1 in the hand, and less the nearer it is to its place again.
    pub lifted: f32,
    /// Only fades away.
    pub is_gone: bool,
}

const RADIUS: f32 = 12.0;

impl RenderOnce for LayerRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { look, page, model, lifted, is_gone } = self;
        let key = ElementId::Name(look.key.clone());
        let part = |name: &'static str| child_id(&key, name);
        let is = |state: RowState| f32::from(look.state == state);
        let (own, now) = touch(part("row"), is(RowState::Selected), false, window, cx);
        let ghost = eased(part("ghost"), is(RowState::Ghost), FADE, window, cx);
        let on = eased(part("on"), f32::from(look.is_on), FADE, window, cx);

        let picture = match &look.thumb {
            Some(recipe) => {
                let shown = picture(part("thumb"), &model, recipe.clone(), Detail::Small).radius(7.0).once();
                div().size_full().child(shown).into_any_element()
            }
            None => {
                let words = div().size_full().rounded(px(7.0)).bg(fg().opacity(0.14)).flex().items_center().justify_center();
                words.child(poster("Aa", 14.0, 110.0)).into_any_element()
            }
        };
        let line = |id: ElementId, words: &SharedString, draw: fn(SharedString) -> gpui::Div| turning(id, words.clone(), draw);
        let words = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(1.0))
            .opacity(0.5 + 0.5 * on)
            .child(line(part("title"), &look.title, |words| sans(14.0).font_weight(FontWeight::SEMIBOLD).truncate().child(words)))
            .child(line(part("note"), &look.note, |words| sans(12.0).text_color(quiet()).truncate().child(words)));

        let mut row = div()
            .id(part("row"))
            .size_full()
            .relative()
            .flex()
            .items_center()
            .gap(px(11.0))
            .px(px(8.0))
            .rounded(px(RADIUS))
            .when(lifted > 0.0, |el| el.bg(theme::panel().opacity(0.9 * lifted)))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(RADIUS))
                    .border_1()
                    .border_color(fg().opacity(0.4 * ghost))
                    .bg(fg().opacity((0.16 * now.on.max(lifted)).max(0.07 * now.hover * (1.0 - now.on) * (1.0 - ghost)))),
            )
            .child(div().relative().flex_none().w(px(58.0)).h(px(38.0)).opacity(0.35 + 0.65 * on).child(picture))
            .child(words);
        if is_gone {
            return row.into_any_element();
        }
        if look.state == RowState::Ghost {
            let plus = icon(Icon::Plus, 17.0).text_color(fg().opacity(0.8));
            return row.child(div().flex_none().w(px(22.0)).flex().justify_center().opacity(ghost).child(plus)).into_any_element();
        }
        row = wire(row, &own, false);
        let Some(layer) = look.id else {
            let press = page.clone();
            let base = row.on_click(move |_, _, cx| {
                _ = press.update(cx, |page, cx| {
                    page.select(Selection::Base, cx);
                    page.know_tip("studio/layers", cx);
                });
            });
            return base.into_any_element();
        };

        let holds = page.clone();
        let act = |change: fn(&mut StudioEditor, Uuid)| {
            let page = page.clone();
            move |cx: &mut App| {
                page.update(cx, |page, cx| page.editor.act(cx, |editor| change(editor, layer))).ok();
            }
        };
        let is_on = look.is_on;
        let small = |name: &'static str, symbol: Icon, tip: &'static str, change: fn(&mut StudioEditor, Uuid)| {
            let act = act(change);
            let el = div().id(part(name)).w(px(26.0)).h(px(32.0)).flex().items_center().justify_center();
            tipped(el, tip)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, _, cx| act(cx))
                .child(icon(symbol, 16.0).text_color(fg().opacity(0.8)))
        };
        let (symbol, tip) = if is_on { (Icon::Eye, "Hide") } else { (Icon::EyeSlash, "Show") };
        let delete = (now.hover > 0.0).then(|| small("delete", Icon::Xmark, "Delete", |editor, id| editor.delete(id)).opacity(now.hover));
        let buttons = div().relative().flex_none().mr(px(-4.0)).flex().children(delete);
        let row = row.child(buttons.child(small("eye", symbol, tip, |editor, id| editor.toggle(id)))).on_mouse_down(
            MouseButton::Left,
            move |event, _, cx| {
                let from = event.position;
                holds
                    .update(cx, |page, cx| {
                        let start = page.editor.read(cx).row(layer);
                        page.hold(What::Row { id: layer, start, travel: 0.0 }, from, cx);
                    })
                    .ok();
            },
        );
        let (duplicate, toggle, delete) =
            (act(|editor, id| editor.duplicate(id)), act(|editor, id| editor.toggle(id)), act(|editor, id| editor.delete(id)));
        let (duplicate, toggle, delete) = (std::rc::Rc::new(duplicate), std::rc::Rc::new(toggle), std::rc::Rc::new(delete));
        let menu = context_menu(part("menu"), div().h(px(56.0)).child(row)).items(move |_, _| {
            let (duplicate, toggle, delete) = (duplicate.clone(), toggle.clone(), delete.clone());
            vec![
                item("Duplicate").icon(Icon::Copy).on_pick(move |_, cx| duplicate(cx)),
                if is_on { item("Hide").icon(Icon::EyeSlash) } else { item("Show").icon(Icon::Eye) }.on_pick(move |_, cx| toggle(cx)),
                line_item(),
                item("Delete").icon(Icon::Trash).danger().on_pick(move |_, cx| delete(cx)),
            ]
        });
        menu.into_any_element()
    }
}

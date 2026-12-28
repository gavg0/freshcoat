//! "Try on" and the button that keeps in the window's bar, the offer after keeping, and what stands in place of a picture that can't be drawn.

use freshcoat_kit::Mode;
use freshcoat_model::{Detail, LiveView, PageFrame, picture, try_on};
use freshcoat_render::RenderError;
use freshcoat_ui::{FADE, Icon, SNAPPY, button, fg, ground, hot, icon, item, mix, panel, sans, shadow, tipped, touch, wire};
use gpui::{
    AnyElement, App, Context, Div, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use crate::{
    desk,
    kept::{DOT, Kept, has_choice},
    look::{eased, quiet, turning},
    page::StudioPage,
    plan::Plan,
};

const HEIGHT: f32 = PageFrame::BAR.1;

/// As high and as round as the frame's own buttons, or half of one. Filled, on a picture as pale as itself, it has a
/// dark edge.
fn pill(id: &'static str, corners: (f32, f32), main: f32, is_on: bool, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let (own, now) = touch(id, false, !is_on, window, cx);
    let hover = now.hover;
    let glass = ground().opacity(0.74);
    let (left, right) = (px(corners.0), px(corners.1));
    let line = fg().opacity((0.14 + 0.12 * hover) * (1.0 - main));
    let round = |el: Div| el.rounded_tl(left).rounded_bl(left).rounded_tr(right).rounded_br(right);
    let grown = |el: Div| {
        let [left, right] = [corners.0, corners.1].map(|corner| px(corner + 1.0));
        el.rounded_tl(left).rounded_bl(left).rounded_tr(right).rounded_br(right)
    };
    let edge = grown(div()).absolute().inset(px(-1.0)).border_1().border_color(ground().opacity(0.24 * main));
    let el = round(div())
        .id(id)
        .relative()
        .flex_none()
        .h(px(HEIGHT))
        .flex()
        .items_center()
        .bg(mix(glass, fg().opacity(0.94 + 0.06 * hover), main))
        .text_color(mix(fg(), ground(), main))
        .opacity(1.0 - 0.15 * now.press)
        .when(main > 0.0, |el| el.child(edge))
        .child(round(div()).absolute().inset_0().border_1().border_color(line).bg(fg().opacity(0.12 * hover * (1.0 - main))));
    wire(el, &own, !is_on)
}

fn words(text: impl Into<SharedString>) -> Div {
    sans(14.0).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().child(text.into())
}

impl StudioPage {
    pub(crate) fn bar(&mut self, plan: &Plan, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let round = HEIGHT / 2.0;
        let is_compact = plan.window.width < 1240.0;
        let tries = pill("try-on", (round, round), 0.0, true, window, cx)
            .gap(px(8.0))
            .px(px(if is_compact { 15.0 } else { 18.0 }))
            .child(icon(Icon::Eye, 17.0).text_color(fg()))
            .children((!is_compact).then(|| words("Try on")));
        let tries = tipped(tries, "See it on the real desktop").on_click(cx.listener(|own, _, window, cx| {
            own.offer.show(false);
            try_on(own.editor.read(cx).to_try(), &own.model, window, cx);
        }));

        let (editor, model) = (self.editor.read(cx), self.model.read(cx));
        let name = editor.name().to_owned();
        let (kept, has_choice) = (Kept::of(editor, model), has_choice(model));
        let (is_unsaved, shows) = (kept == Kept::Not, matches!(kept, Kept::Shows(_)));
        // Only a picture that is already in the library can be kept twice.
        let has_menu = editor.saved().is_some() && is_unsaved;
        let has_more = has_choice && !is_unsaved;
        let main = eased("keep-main", f32::from(!shows), FADE, window, cx);
        let split = eased("keep-split", f32::from(has_menu), FADE, window, cx);
        let dot = eased("keep-dot", f32::from(shows), FADE, window, cx);
        let more = eased("keep-displays", f32::from(has_more), FADE, window, cx);
        let wide = kept.width(window);
        let wide = eased("keep-width", wide, SNAPPY, window, cx);
        let inner = round + (6.0 - round) * split;
        let ink = mix(fg(), ground(), main);
        let label = turning("keep-label", kept.says(), words);
        let light = div().size(px(DOT)).rounded_full().bg(hot()).shadow(shadow(DOT * 0.7, 0.0, 0.5));
        let light = div().flex_none().w(px((DOT + 9.0) * dot)).opacity(dot).child(light);
        let chevron = div().flex_none().w(px(22.0 * more)).opacity(more).overflow_hidden().flex().justify_end();
        let chevron = chevron.child(icon(Icon::ChevronDown, 14.0).text_color(ink));
        let is_still = shows && !has_more;
        let keep = pill("keep", (round, inner), main, !is_still, window, cx)
            .pl(px(21.0))
            .pr(px(21.0 - 7.0 * split.max(more)))
            .child(light)
            .child(div().flex_none().w(px(wide)).overflow_hidden().child(label))
            .child(chevron);
        let tip = match &kept {
            Kept::Not => None,
            Kept::Is(_) => Some(SharedString::from(format!("{name} is in the library"))),
            Kept::Shows(_) => has_more.then(|| "Choose the display".into()),
        };
        let keep = match tip {
            Some(tip) => tipped(keep, tip),
            None => keep,
        };
        let page = cx.weak_entity();
        let keep = freshcoat_ui::menu("keep-menu", move |_| keep)
            .disabled(is_still)
            .items(move |_, cx| page.update(cx, |own, cx| own.go_on(cx)).unwrap_or_default());
        let more = (split > 0.0).then(|| {
            let chevron = pill("keep-more", (6.0, round), main, has_menu, window, cx).pl(px(10.0)).pr(px(14.0)).opacity(split);
            let chevron = chevron.child(icon(Icon::ChevronDown, 14.0).text_color(ink));
            let (editor, model) = (self.editor.clone(), self.model.clone());
            freshcoat_ui::menu("copy-menu", move |_| chevron).disabled(!has_menu).items(move |_, _| {
                let (editor, model) = (editor.clone(), model.clone());
                vec![item("Keep as a new picture").on_pick(move |_, cx| model.update(cx, |model, cx| desk::keep_copy(&editor, model, cx)))]
            })
        });
        // Not on the buttons themselves: the menu around one of them has to hear its click.
        // One shadow under both, or the menu's would lie on Keep.
        let both = div().flex().gap(px(split)).rounded(px(round)).shadow(shadow(8.0, 2.0, 0.4 * main)).child(keep).children(more);
        div().occlude().flex().gap(px(8.0)).child(tries).child(both)
    }

    /// After keeping a new picture: which collection it should go into, too.
    pub(crate) fn offer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let shown = self.offer.now(window);
        if shown == 0.0 {
            return None;
        }
        let saved = self.editor.read(cx).saved()?.clone();
        let model = self.model.read(cx);
        let collections: Vec<_> = model
            .collections()
            .iter()
            .map(|own| (own.id.clone(), own.name.clone(), model.strip(own).first().and_then(|slot| model.recipe(slot))))
            .collect();
        let row = |id: SharedString, title: String, face: AnyElement, window: &mut Window, cx: &mut Context<Self>| {
            let (own, now) = touch(id.clone(), false, false, window, cx);
            let el = div().id(id).flex().items_center().gap(px(11.0)).p(px(8.0)).rounded(px(10.0)).bg(fg().opacity(0.1 * now.hover));
            let face = div().relative().flex_none().w(px(50.0)).h(px(33.0)).child(face);
            wire(el.child(face).child(sans(14.0).flex_1().truncate().child(title)), &own, false)
        };
        let mut rows = Vec::new();
        for (index, (id, name, recipe)) in collections.into_iter().enumerate() {
            let face = picture(("offered", index), &self.model, recipe, Detail::Small).radius(6.0).into_any_element();
            let picked = saved.id.clone();
            let row = row(format!("offer-{id}").into(), name, face, window, cx);
            rows.push(row.on_click(cx.listener(move |own, _, _, cx| {
                let is_in = own.model.update(cx, |model, cx| model.add(std::slice::from_ref(&picked), &id, None, cx));
                own.offer.show(!is_in);
                cx.notify();
            })));
        }
        let plus = div().size_full().rounded(px(6.0)).bg(fg().opacity(0.1)).flex().items_center().justify_center();
        let plus = plus.child(icon(Icon::Plus, 15.0).text_color(fg())).into_any_element();
        let made = saved.clone();
        let new = row("offer-new".into(), "New collection".into(), plus, window, cx).on_click(cx.listener(move |own, _, _, cx| {
            let is_made = own.model.update(cx, |model, cx| {
                let collection = model.new_collection(&made.name, vec![made.id.clone()], Mode::default(), cx);
                model.collection(&collection.id).is_some()
            });
            own.offer.show(!is_made);
            cx.notify();
        }));
        let head = div()
            .px(px(8.0))
            .pb(px(8.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(words(format!("{} is in the library", saved.name)).truncate())
            .child(sans(12.0).text_color(quiet()).child("Add it to a collection, too"));
        let list = div().id("offers").max_h(px(260.0)).overflow_y_scroll().flex().flex_col().gap(px(2.0)).children(rows);
        let (top, height) = PageFrame::BAR;
        let sheet = panel()
            // It lies over another panel full of words.
            .bg(ground())
            .absolute()
            .top(px(top + height + 10.0 - 4.0 * (1.0 - shown)))
            // Under Keep, left of the gear.
            .right(px(20.0 + 46.0 + 8.0))
            .w(px(268.0))
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .opacity(shown)
            .child(head)
            .child(list)
            .child(new);
        let close = cx.listener(|own, _, _, cx| {
            own.offer.show(false);
            cx.notify();
        });
        // The bar stays in reach: its button goes on where it was.
        let behind = div().absolute().inset_0().top(px(top + height));
        let behind = self.offer.is_shown().then(|| behind.occlude().on_mouse_down(MouseButton::Left, close));
        Some(div().absolute().inset_0().children(behind).child(div().occlude().child(sheet)).into_any_element())
    }

    /// Over the picture when it can't be drawn.
    pub(crate) fn problem(&mut self, area: freshcoat_kit::Rect, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let problem = self.live.read(cx).problem()?;
        let is_photo = *problem == RenderError::PhotoMissing;
        let (head, line) = if is_photo {
            // Nothing is synced here: the file itself is gone, or was never copied over.
            (
                "This photo isn't on this Mac".to_owned(),
                "Its file is missing from the library. Your layers and colours are safe.".to_owned(),
            )
        } else {
            ("The picture couldn't be drawn".to_owned(), problem.to_string())
        };
        let live = self.live.clone();
        let again = button("again", "Try again").main().small().on_click(move |_, _, cx| live.update(cx, LiveView::again));
        let other =
            is_photo.then(|| button("other", "Use another photo").small().on_click(cx.listener(|own, _, _, cx| own.pick_photo(cx))));
        let el = div().absolute().left(px(area.x as f32)).top(px(area.y as f32)).w(px(area.width as f32)).h(px(area.height as f32));
        Some(
            el.bg(ground().opacity(0.7)).flex().items_center().justify_center().child(
                div()
                    .max_w(px(310.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .text_center()
                    .gap(px(8.0))
                    .child(sans(17.0).font_weight(FontWeight::SEMIBOLD).child(head))
                    .child(sans(13.0).text_color(fg().opacity(0.7)).child(line))
                    .child(div().pt(px(8.0)).flex().gap(px(8.0)).child(again).children(other)),
            ),
        )
    }
}

#[cfg(test)]
mod tests;

//! The buttons under the large picture.

use freshcoat_kit::{Picture, Showing, Size};
use freshcoat_model::WallpaperModel;
use freshcoat_ui::{
    Icon, button, look, menu,
    motion::{Glide, glide},
    sans,
};
use gpui::{Context, FontWeight, IntoElement, ParentElement, Styled, div, px};

use crate::{
    menus::PUT_ON,
    missing::{CHOOSE_AGAIN, choose_again},
    parts::dot,
    wall::Wall,
};

/// What the first button is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stand {
    Off,
    On,
    /// Its photo isn't on this Mac.
    Missing,
}

impl Wall {
    pub(crate) fn look_actions(
        &self,
        room: Size,
        now: &Picture,
        stands: Vec<(Stand, f32)>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let desk = self.desk(cx);
        let showing = Showing::Picture(now.id.clone());
        let is_narrow = room.width < 720.0;
        let small = move |button: freshcoat_ui::Button| if is_narrow { button.icon_only() } else { button };
        let (stand, set_shown) = stands.last().copied().unwrap_or((Stand::Off, 1.0));
        let is_missing = stand == Stand::Missing;
        let set = if is_missing {
            let (id, model) = (now.id.clone(), self.model.clone());
            button("again", CHOOSE_AGAIN).main().on_click(move |_, _, cx| choose_again(&id, &model, cx)).into_any_element()
        } else if desk.is_separate(cx) {
            let (desk, showing) = (desk.clone(), showing.clone());
            menu("put on menu", move |_| button("put on", PUT_ON).main()).items(move |_, cx| desk.displays(&showing, cx)).into_any_element()
        } else if stand == Stand::On {
            sans(14.0)
                .flex()
                .items_center()
                .gap(px(8.0))
                .h(px(look::BUTTON))
                .pr(px(8.0))
                .font_weight(FontWeight::MEDIUM)
                .whitespace_nowrap()
                .child(dot(9.0))
                .child("On your desktop")
                .into_any_element()
        } else {
            let set = desk.go(move |wall, _, cx| wall.put_on(&showing, None, cx));
            button("put on", PUT_ON).main().on_click(move |_, window, cx| set(window, cx)).into_any_element()
        };
        let (try_on, studio, add) = (now.id.clone(), now.id.clone(), now.id.clone());
        let more = {
            let (desk, id) = (desk.clone(), now.id.clone());
            menu("more menu", |_| button("more", "").icon(Icon::Ellipsis).icon_only()).items(move |_, cx| desk.look(&id, cx))
        };
        let try_on = small(button("try", "Try it on").icon(Icon::Eye))
            .on_click(cx.listener(move |own, _, window, cx| own.try_on(&try_on, window, cx)));
        let waits = WallpaperModel::use_words(&self.model.read(cx).waits_for(&now.recipe));
        // There is little to change before its shape is there.
        let studio = match waits {
            Some(words) => {
                let recipe = now.recipe.clone();
                small(button("use shape", words).icon(Icon::Checkmark)).on_click(cx.listener(move |own, _, _, cx| {
                    own.model.update(cx, |model, cx| model.ask_about_shapes(model.waits_for(&recipe), cx));
                }))
            }
            None => small(button("studio", "Change it in the Studio").icon(Icon::Sliders))
                .on_click(cx.listener(move |own, _, _, cx| own.open_studio(&studio, cx))),
        };
        let add = menu("add menu", move |_| small(button("add", "Add to a collection").icon(Icon::Plus)))
            .items(move |_, cx| desk.add(std::slice::from_ref(&add), cx));
        let changes =
            (!is_missing).then(|| [glide("try place", try_on).into_any_element(), glide("studio place", studio).into_any_element()]);
        let delete = is_missing.then(|| {
            let delete = button("delete", "Delete").tip("Delete (⌘⌫)").on_click(cx.listener(|own, _, _, cx| own.delete_look(cx)));
            glide("delete place", delete)
        });
        Glide::room(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().opacity(set_shown).child(set))
                .children(changes.into_iter().flatten())
                .children(delete)
                .child(glide("add place", add))
                .child(glide("more place", more)),
        )
    }

    pub(crate) fn look_around(&self, now: &Picture, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let has_others = self.memory.order().iter().any(|id| *id != now.id);
        let step = |id: &'static str, symbol: Icon, words: &'static str, by: isize, cx: &mut Context<Self>| {
            button(id, words).icon(symbol).icon_only().on_click(cx.listener(move |own, _, _, cx| own.step_look(by, cx)))
        };
        let steps = has_others.then(|| {
            div().flex().gap(px(2.0)).child(step("before", Icon::ChevronLeft, "Picture before (←)", -1, cx)).child(step(
                "next",
                Icon::ChevronRight,
                "Next picture (→)",
                1,
                cx,
            ))
        });
        let back = button("back", "Back").key("esc").on_click(cx.listener(|own, _, _, cx| own.close_look(cx)));
        div().flex().flex_none().items_center().gap(px(8.0)).children(steps).child(back)
    }
}

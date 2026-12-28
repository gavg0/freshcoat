//! "3 chosen" and what can be done with them.

use freshcoat_kit::{PictureID, Showing, Size};
use freshcoat_ui::{
    Follow, Icon, SNAPPY, button, menu,
    motion::{Glide, glide},
    panel, sans,
};
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Styled, Window, div, px};

use crate::{menus::PUT_ON, wall::Wall};

/// How much of the page's foot it takes, for the notices.
pub const REACH: f32 = 92.0;

pub struct Bar {
    shown: Follow,
    /// The chosen ones, also while it leaves.
    ids: Vec<PictureID>,
}

impl Default for Bar {
    fn default() -> Self {
        Self { shown: Follow::new(0.0, SNAPPY), ids: Vec::new() }
    }
}

impl Wall {
    /// The bar for the chosen pictures, to go over the page.
    pub fn bar(&mut self, room: Size, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let is_on = !self.memory.selection.is_empty();
        if is_on {
            self.bar.ids = self.memory.chosen();
        }
        self.bar.shown.to(f32::from(is_on));
        let shown = self.bar.shown.now(window);
        if !is_on && shown <= 0.01 {
            return None;
        }
        let ids = self.bar.ids.clone();
        let is_narrow = room.width < 760.0;
        let desk = self.desk(cx);

        let set = match &ids[..] {
            [one] if !desk.is_missing(one, cx) => {
                let showing = Showing::Picture(one.clone());
                let button = button("put on", PUT_ON);
                let set = if desk.is_separate(cx) {
                    let desk = desk.clone();
                    menu("put on menu", move |_| button).items(move |_, cx| desk.displays(&showing, cx)).into_any_element()
                } else {
                    let set = desk.go(move |wall, _, cx| wall.put_on(&showing, None, cx));
                    button.on_click(move |_, window, cx| set(window, cx)).into_any_element()
                };
                Some(glide("put on place", set))
            }
            _ => None,
        };
        let export = (!desk.there(&ids, cx).is_empty()).then(|| {
            let (desk, ids) = (desk.clone(), ids.clone());
            let own = menu("export menu", |_| button("export", "Export"));
            glide("export place", own.items(move |_, cx| desk.export_as(&ids, cx)))
        });
        let count = sans(15.0)
            .font_weight(FontWeight::SEMIBOLD)
            .whitespace_nowrap()
            .pr(px(if is_narrow { 10.0 } else { 22.0 }))
            .child(format!("{} chosen", ids.len()));
        let leave = button("leave", "Leave all out (esc)").quiet().icon(Icon::Xmark).icon_only();
        let row = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .p(px(10.0))
            .child(leave.on_click(cx.listener(|own, _, _, cx| own.choose(|selection| selection.clear(), cx))))
            .child(count)
            .child(button("delete", "Delete").tip("Delete (⌘⌫)").on_click(cx.listener(|own, _, _, cx| own.delete_chosen(cx))))
            .children(set)
            .children(export)
            .child(glide(
                "add place",
                menu("add menu", |_| button("add", "Add to a collection").main()).items(move |_, cx| desk.add(&ids, cx)),
            ));
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(26.0 - 90.0 * (1.0 - shown)))
                .flex()
                .justify_center()
                .opacity(shown.clamp(0.0, 1.0))
                .child(div().id("bar").occlude().child(panel().strong().radius(22.0).child(Glide::room(row))))
                .into_any_element(),
        )
    }
}

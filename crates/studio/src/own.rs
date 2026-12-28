//! Shapes and effects from the Shapes folder: a new one, and what the panel says about one that is selected.

use freshcoat_kit::{Own, Tray};
use freshcoat_ui::{button, fg, sans};
use gpui::{Context, ParentElement, Styled, div, px};

use crate::{
    page::StudioPage,
    settings::{SIDE, Section, section},
};

impl StudioPage {
    /// Writes a file that works and puts it into the picture. From then on the picture follows the file.
    pub(crate) fn begin_own(&mut self, tray: Tray, cx: &mut Context<Self>) {
        let is_effect = tray != Tray::Shape;
        let begun = self.model.update(cx, |model, cx| model.begin_shape(tray, cx));
        cx.spawn(async move |this, cx| {
            let Some(own) = begun.await else { return };
            this.update(cx, |page, cx| {
                page.show_tray(tray, cx);
                page.take_option(&format!("{}.{}", if is_effect { "effect" } else { "shape" }, own.word()), cx);
                page.model.read(cx).reveal_shape(own);
            })
            .ok();
        })
        .detach();
    }

    /// Where it comes from, or that it isn't there.
    pub(crate) fn own_section(&self, own: Own, cx: &Context<Self>) -> Section {
        let model = self.model.clone();
        let lack = self.model.read(cx).lack(self.editor.read(cx).recipe());
        let is_drawn = lack.is_some_and(|lack| lack.is_drawn);
        let waits = self.model.read(cx).waiting_shape(own).is_some();
        section(move |_, _| {
            let line = |words: String| sans(12.5).line_height(px(17.0)).text_color(fg().opacity(0.72)).child(words);
            let seen = if is_drawn { "This is how the picture looked last." } else { "Only its colours are here." };
            if waits {
                let model = model.clone();
                let ask = move |cx: &mut gpui::App| model.update(cx, |model, cx| model.ask_about_shapes(vec![own], cx));
                let ask = button("use shape", "Use it…").small().on_click(move |_, _, cx| ask(cx));
                let words = line(format!("It came with the picture and waits for your yes. {seen}"));
                return div()
                    .py(px(12.0))
                    .pl(px(2.0 * SIDE))
                    .pr(px(SIDE))
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(10.0))
                    .child(words)
                    .child(ask);
            }
            if !own.is_here() {
                let words = format!("It isn't in the Shapes folder. {seen} When its file is back, so is the picture.");
                return div().py(px(12.0)).pl(px(2.0 * SIDE)).pr(px(SIDE)).child(line(words));
            }
            let model = model.clone();
            let show = button("show file", "Show file").small().on_click(move |_, _, cx| model.read(cx).reveal_shape(own));
            let words = line("From your Shapes folder".into());
            div().py(px(12.0)).pl(px(2.0 * SIDE)).pr(px(SIDE)).flex().items_center().justify_between().gap(px(8.0)).child(words).child(show)
        })
    }
}

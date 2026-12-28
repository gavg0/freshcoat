//! Draws the three tools. Everything about a tool is a function of how wide it is: turn round half way and it goes back.

use freshcoat_model::{Detail, picture};
use freshcoat_ui::{
    context_menu, fg, ground,
    motion::{lerp, smoothstep},
};
use freshcoat_wall::parts::{fall, shade};
use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};

use super::{Frame, Tool, foot::Buttons, studio::Studio, words};
use crate::{HomePage, layout::Stage};

/// The words of an open tool come up by so much.
const RISE: f32 = 14.0;
/// From how far open on its buttons can be pressed.
const READY: f32 = 0.7;
/// A click so soon after it began to open was still meant for the strip.
const FRESH: f64 = 0.45;

impl HomePage {
    /// `slides` is how far the pictures lag behind the page that is scrolled, `leaves` how far the tools are gone, 0 to 1.
    pub(crate) fn stage(&mut self, frame: &Frame, slides: f32, leaves: f32, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let places = frame.stage.places(frame.shares);
        let tools: Vec<_> = Tool::ALL.into_iter().map(|tool| self.tool(tool, frame, places[tool.index()], slides, window, cx)).collect();
        let dark = (leaves > 0.0).then(|| div().absolute().inset_0().bg(ground().opacity(0.55 * leaves)));
        div().absolute().top_0().left_0().w_full().h(px(frame.stage.height)).overflow_hidden().children(tools).children(dark)
    }

    fn tool(
        &mut self,
        tool: Tool,
        frame: &Frame,
        (left, width): (f32, f32),
        slides: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (stage, share) = (frame.stage, frame.shares[tool.index()]);
        let height = stage.height;
        let (big, look) = match tool {
            Tool::Studio => (&self.tools.studio.big, Some(self.tools.studio.recipe.clone())),
            Tool::Shuffle => (&self.tools.shuffle.big, self.tools.shuffle.look().map(|look| (**look).clone())),
            Tool::Library => (&self.tools.library.big, self.tools.library.facts.look.clone()),
        };
        // A spring goes a little too far: then the picture grows with it instead of showing its edge.
        let wide = stage.open.max(width);
        let tall = height * wide / stage.open;
        let still = big
            .film
            .has_failed()
            .then(|| picture(("still", tool.index()), &self.model, look, Detail::Large).aspect(f64::from(wide / tall)).radius(0.0));
        let (light, shown, film) = (big.light(), big.shown(), big.element());
        let video = self.tools.library.video().filter(|_| tool == Tool::Library);
        let print = div()
            .absolute()
            .left(px((width - wide) / 2.0))
            .top(px((height - tall) / 2.0 + slides))
            .w(px(wide))
            .h(px(tall))
            .children(still)
            .child(film)
            .children(video.map(|video| div().absolute().inset_0().child(video)));

        let hover = self.tools.hovers[tool.index()].at();
        let strip = 1.0 - smoothstep(0.0, 0.33, share);
        let open = smoothstep(0.6, 1.0, share);
        let waits = self.model.read(cx).unfinished().map(|work| work.draft.name.clone());
        let is_empty = tool == Tool::Library && !self.tools.library.facts.on.is_set;
        let body = div()
            .relative()
            .w(px(width))
            .h(px(height))
            .overflow_hidden()
            .bg(ground())
            .child(print)
            .when(is_empty, |el| el.child(div().absolute().inset_0().bg(ground().opacity(0.5))))
            .when(tool == Tool::Studio, |el| el.children(light_line(frame, width).map(|line| line.opacity(shown))))
            .child(dusk(height, 0.58, light))
            .child(shade(f64::from(height) * 0.24, 0.4, true))
            .when(hover > 0.0, |el| el.child(div().absolute().inset_0().bg(fg().opacity(0.07 * hover))))
            .when(strip > 0.0, |el| el.child(words::strip(tool, stage.strip, &self.tools.library.facts, waits.as_deref()).opacity(strip)));
        let body = if open > 0.0 {
            let words = self.open_words(tool, frame, open, share >= READY, window, cx);
            body.child(words.left(px(stage.open_left(tool) - left)))
        } else {
            body
        };
        let body = body.id(("tool", tool.index())).cursor_pointer().on_click(cx.listener(move |own, _, _, cx| own.press_tool(tool, cx)));
        let whole = div().absolute().top_0().left(px(left));
        if tool == Tool::Library || tool == Tool::Studio && self.model.read(cx).unfinished().is_none() {
            return whole.child(body).into_any_element();
        }
        let own = self.own.clone();
        let menu = context_menu(("tool-menu", tool.index()), body).items(move |_, cx| {
            let own = own.upgrade();
            own.map(|own| if tool == Tool::Studio { own.read(cx).studio_menu(cx) } else { own.read(cx).shuffle_menu(cx) })
                .unwrap_or_default()
        });
        whole.child(menu).into_any_element()
    }

    /// A strip opens, the one that is open leads to its page.
    fn press_tool(&mut self, tool: Tool, cx: &mut Context<Self>) {
        if self.tools.open != tool {
            return self.open_tool(tool, cx);
        }
        if self.tools.clock() - self.tools.opened > FRESH {
            self.go_to(tool, cx);
        }
    }

    /// As wide as the open tool and where that will be, so the words stand still while it swings.
    fn open_words(&mut self, tool: Tool, frame: &Frame, shown: f32, is_ready: bool, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let stage = frame.stage;
        let drop = if tool == Tool::Studio { self.tools.studio.holds.now(window).clamp(0.0, 1.0) } else { 0.0 };
        let (buttons, side): (Buttons, _) = match tool {
            Tool::Studio => (self.studio_buttons(window, cx), Some(self.studio_panel(frame, window, cx))),
            Tool::Shuffle => (self.shuffle_buttons(window, cx), None),
            Tool::Library => (self.library_buttons(stage.open - 2.0 * Stage::LEFT, window, cx), self.next_ones(frame, window, cx)),
        };
        let foot = stage.foot(buttons.width);
        let light = match tool {
            Tool::Studio => &self.tools.studio.big,
            Tool::Shuffle => &self.tools.shuffle.big,
            Tool::Library => &self.tools.library.big,
        }
        .light();
        let over = match tool {
            Tool::Studio if self.tools.studio.is_copying => Some(words::said("Copying it into your library…")),
            Tool::Studio => self.waiting(cx),
            Tool::Shuffle => None,
            Tool::Library => Some(words::on_now(&self.tools.library.facts).children(self.hold(cx))),
        };
        let row = buttons.row().absolute().bottom(px(Stage::BOTTOM));
        let row = if foot.is_above { row.left(px(Stage::LEFT)) } else { row.right(px(Stage::LEFT)) };
        let quiet = shown * (1.0 - drop);
        div()
            .absolute()
            .top(px(RISE * (1.0 - shown)))
            .w(px(stage.open))
            .h(px(stage.height))
            .when(drop > 0.0, |el| el.child(div().absolute().inset_0().bg(ground().opacity(0.5 * drop))))
            // The words reach higher then, highest with a line over the name.
            .when(foot.is_above, |el| {
                let (reach, much) = if over.is_some() { (1.35, 0.66) } else { (0.85, 0.4) };
                el.child(dusk(stage.height, reach, light).opacity(shown * lerp(0.6, 1.0, light) * much))
            })
            .child(words::open(tool, &foot, stage.open - 2.0 * Stage::LEFT, over, drop).opacity(shown))
            .child(row.block_mouse_except_scroll().opacity(quiet))
            .children(side.map(|side| div().absolute().inset_0().opacity(quiet).child(side)))
            // Half there nobody means a button.
            .when(!is_ready, |el| {
                let wait = div().id(("wait", tool.index())).absolute().inset_0().block_mouse_except_scroll();
                el.child(wait.on_click(cx.listener(move |own, _, _, cx| own.press_tool(tool, cx))))
            })
    }
}

/// On its left the picture is bare, on its right behind glass.
fn light_line(frame: &Frame, width: f32) -> Option<Div> {
    let at = width / 2.0 + (Studio::line(frame) - 0.5) * frame.stage.open;
    (at > -3.0).then(|| div().absolute().top_0().h_full().w(px(3.0)).left(px(at - 1.5)).bg(fg()))
}

/// Darker towards the words, up to this share of the height. A light picture needs more of it where the small line stands.
/// It ends before the ground does, so the picture keeps its lower edge.
fn dusk(height: f32, reach: f32, light: f32) -> Div {
    let stops = [(0.0, 0.84, 0.88), (0.16, 0.71, 0.85), (0.46, 0.45, 0.66), (0.72, 0.2, 0.26), (1.0, 0.0, 0.0)];
    fall(stops.map(|(at, dark, bright)| (at, lerp(dark, bright, light))), f64::from(height * reach), false).bottom_0()
}

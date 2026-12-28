use freshcoat_ui::{fg, look, touch, wire};
use gpui::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, StatefulInteractiveElement, Styled,
    Window, div, px,
};

type Act = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A row of a list that can be clicked.
#[derive(IntoElement)]
pub struct Pick {
    id: ElementId,
    is_on: bool,
    act: Act,
    children: Vec<AnyElement>,
}

pub fn pick(id: impl Into<ElementId>, act: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Pick {
    Pick { id: id.into(), is_on: false, act: Box::new(act), children: Vec::new() }
}

impl Pick {
    pub fn on(mut self, on: bool) -> Self {
        self.is_on = on;
        self
    }
}

impl ParentElement for Pick {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Pick {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (own, now) = touch(self.id.clone(), self.is_on, false, window, cx);
        let fill = 0.13 * now.on + 0.08 * now.hover * (1.0 - now.on) + 0.05 * now.press;
        let el = div().id(self.id).p(px(8.0)).rounded(px(look::STRIP_RADIUS)).bg(fg().opacity(fill.min(1.0)));
        wire(el, &own, false).on_click(self.act).children(self.children)
    }
}

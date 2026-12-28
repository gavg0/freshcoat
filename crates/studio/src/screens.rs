use freshcoat_kit::{DisplayInfo, Recipe};
use freshcoat_model::{Detail, WallpaperModel, picture};
use freshcoat_ui::{child_id, fg, picture_edge, sans, tipped, touch, wire};
use gpui::{
    App, Context, ElementId, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderOnce, StatefulInteractiveElement,
    Styled, WeakEntity, Window, div, prelude::FluentBuilder, px,
};

use crate::page::StudioPage;

/// Every display with the picture in its own shape, all equally high.
#[derive(IntoElement, Clone)]
pub struct ScreenTiles {
    id: &'static str,
    displays: Vec<DisplayInfo>,
    recipe: Recipe,
    chosen: Option<String>,
    height: f32,
    /// Room for a name that is longer than its screen is wide.
    name_width: f32,
    page: WeakEntity<StudioPage>,
    model: Entity<WallpaperModel>,
}

const GAP: f32 = 12.0;

impl StudioPage {
    pub(crate) fn screens(
        &self,
        id: &'static str,
        chosen: Option<String>,
        width: f32,
        most: f32,
        name_width: f32,
        cx: &Context<Self>,
    ) -> ScreenTiles {
        let model = self.model.read(cx);
        let displays = if model.displays().is_empty() { vec![model.main_display()] } else { model.displays().to_vec() };
        let shapes: f32 = displays.iter().map(|display| display.size.aspect() as f32).sum();
        let height = ((width - GAP * (displays.len() - 1) as f32) / shapes.max(0.1)).min(most);
        let recipe = self.editor.read(cx).settled().clone();
        ScreenTiles { id, displays, recipe, chosen, height, name_width, page: cx.weak_entity(), model: self.model.clone() }
    }

    /// The switch under the stage goes to another display. In the panel a second click fills the window again.
    fn look_at(&mut self, display: &str, cx: &mut Context<Self>) {
        if self.editor.read(cx).is_text() {
            self.stage_display = Some(display.to_owned());
        } else {
            self.looks_at = (self.looks_at.as_deref() != Some(display)).then(|| display.to_owned());
        }
        cx.notify();
    }
}

impl RenderOnce for ScreenTiles {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tiles: Vec<_> = self
            .displays
            .iter()
            .map(|display| {
                let id = ElementId::Name(format!("{}-{}", self.id, display.id).into());
                let is_on = self.chosen.as_ref() == Some(&display.id);
                let (own, now) = touch(id.clone(), is_on, false, window, cx);
                let aspect = display.size.aspect();
                let width = self.height * aspect as f32;
                let shown =
                    picture(child_id(&id, "picture"), &self.model, self.recipe.clone(), Detail::Small).aspect(aspect).radius(8.0).once();
                let face = div().relative().w(px(width)).h(px(self.height)).child(shown).child(picture_edge(8.0, now.on));
                let name = sans(12.0).w(px(width.max(self.name_width))).truncate().text_center();
                let name =
                    name.when(is_on, |el| el.font_weight(FontWeight::MEDIUM)).text_color(fg().opacity(0.62 + 0.38 * now.hover.max(now.on)));
                let tip = if is_on { "Fill the window again".to_owned() } else { format!("Show all of {}", display.name) };
                let (page, picked) = (self.page.clone(), display.id.clone());
                let el = div().id(id).flex().flex_col().items_center().gap(px(7.0)).child(face).child(name.child(display.name.clone()));
                let el = wire(el, &own, false).on_click(move |_, _, cx| _ = page.update(cx, |page, cx| page.look_at(&picked, cx)));
                if self.id == "switch" { el } else { tipped(el, tip) }
            })
            .collect();
        div().flex().items_start().gap(px(GAP)).children(tiles)
    }
}

//! The displays, small and beside each other as they stand on the desk. A click looks at one, what is dropped on it is put on.

use freshcoat_kit::{DisplayInfo, PixelSize, Rect, Showing};
use freshcoat_model::{HomeText, Route, ScreenText, WallpaperDrag, WallpaperModel};
use freshcoat_screens::{DisplayShape, DisplayTile, beside};
use freshcoat_ui::{Follow, HOVER, Icon, Item, SNAPPY, context_menu, fg, item, line_item, sans, tip};
use freshcoat_wall::parts::{dot, sharp, text_width};
use gpui::{
    AnyElement, Context, DragMoveEvent, ElementId, ExternalPaths, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use super::{
    inside::{Inside, Sight},
    stands::Still,
};
use crate::{
    layout::Layout,
    page::LibraryPage,
    shown::{chosen_display, is_each},
};

/// What one of them remembers between frames.
pub(super) struct Small {
    hover: Follow,
    ring: Follow,
    target: Follow,
    pressed: Follow,
    inside: Inside,
    /// Its lock screen stands still.
    stands: Follow,
}

impl Default for Small {
    fn default() -> Self {
        Self {
            hover: Follow::new(0.0, HOVER),
            ring: Follow::new(0.0, SNAPPY),
            target: Follow::new(0.0, SNAPPY),
            pressed: Follow::new(0.0, HOVER),
            inside: Inside::default(),
            stands: Follow::new(0.0, SNAPPY),
        }
    }
}

const GAP: f32 = 26.0;
const AWAY: &str = "Not connected";
const STANDS: &str = "Stands still";
/// The line that says so, under the name.
const LINE: f32 = 16.0;

/// Those that are connected, and those whose wallpaper waits until they are back.
fn all(model: &WallpaperModel) -> Vec<(DisplayInfo, bool)> {
    let mut all: Vec<_> = model.displays().iter().map(|display| (display.clone(), true)).collect();
    // Beyond the ones that are there.
    let mut x = all.iter().map(|(display, _)| display.frame.max_x()).fold(0.0, f64::max) + 1.0;
    let highest = all.iter().map(|(display, _)| display.frame.height).fold(900.0, f64::max);
    for (id, memory) in model.state().displays.iter().filter(|(_, memory)| memory.running.is_some()) {
        if all.iter().any(|(display, _)| display.id == *id) {
            continue;
        }
        let PixelSize { width, height, .. } = memory.size;
        let high = (f64::from(height) / 2.0).min(highest);
        let wide = high * f64::from(width) / f64::from(height.max(1));
        all.push((DisplayInfo::new(id.clone(), memory.name.clone(), memory.size, Rect::new(x, 0.0, wide, high)), false));
        x += wide + 1.0;
    }
    all
}

impl LibraryPage {
    pub(super) fn small_displays(&mut self, layout: &Layout, place: Rect, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let model = self.model.read(cx);
        let displays = all(model);
        let chosen = chosen_display(model, self.shown.display.as_deref()).id;
        let infos: Vec<_> = displays.iter().map(|(display, _)| display.clone()).collect();
        let stands = |id: &str| Still::of(model, Some(id)).filter(|still| !still.is_hushed);
        let has_line = displays.iter().any(|(display, is_there)| *is_there && stands(&display.id).is_some());
        self.top.small_line.to(f32::from(has_line));
        // The line takes its room from the pictures.
        let line = LINE * self.top.small_line.now(window).clamp(0.0, 1.0);
        let most = if layout.is_wide { 78.0 } else { 58.0 } - line;
        // Room for a name under each, also under a small one, and as much as it needs while the others have theirs.
        let count = displays.len().max(1) as f32;
        let room = place.width as f32;
        let named = |display: &DisplayInfo, is_there: bool| -> f32 {
            let words = if is_there { display.name.as_str() } else { AWAY };
            text_width(words, 14.0, FontWeight::SEMIBOLD, window) as f32 + 14.0
        };
        let share = (room - GAP * (count - 1.0)) / count;
        let least: Vec<f32> = infos.iter().zip(&displays).map(|(info, (_, is_there))| named(info, *is_there)).collect();
        let is_wide = least.iter().sum::<f32>() + GAP * (count - 1.0) > room;
        let cell = |id: &str, shape: &DisplayShape| {
            let least = infos.iter().position(|info| info.id == id).map_or(0.0, |at| least[at]);
            shape.width.max(if is_wide { least.min(share) } else { least })
        };
        let cells = |shapes: &[(String, DisplayShape)]| shapes.iter().map(|(id, shape)| cell(id, shape) + GAP).sum::<f32>() - GAP;
        let mut shapes = beside(&infos, (room, most, 26.0), GAP);
        let mut tried = room;
        while cells(&shapes) > room + 0.5 && tried > 80.0 {
            tried -= 12.0;
            shapes = beside(&infos, (tried, most, 18.0), GAP);
        }
        let top = if layout.is_wide { 16.0 } else { 10.0 };
        let mut x = 0.0;
        let mut parts = Vec::with_capacity(shapes.len());
        for (id, shape) in shapes {
            let Some((display, is_there)) = displays.iter().find(|(display, _)| display.id == id).cloned() else { continue };
            let cell = cell(&id, &shape);
            parts.push(self.small_display(&display, is_there, chosen == id, shape, (x, cell, top + most, line), window, cx));
            x += cell + GAP;
        }
        self.top.smalls.retain(|id, _| displays.iter().any(|(display, _)| display.id == *id));
        div().relative().size_full().children(parts).into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn small_display(
        &mut self,
        display: &DisplayInfo,
        is_there: bool,
        is_chosen: bool,
        shape: DisplayShape,
        (x, cell, foot, line): (f32, f32, f32, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = display.id.clone();
        let is_target = !self.held.is_large && self.held.display.as_deref() == Some(id.as_str());
        let small = self.top.smalls.entry(id.clone()).or_default();
        small.ring.to(f32::from(is_chosen && is_there));
        small.target.to(f32::from(is_target));
        let (hover, ring, target) = (small.hover.now(window), small.ring.now(window), small.target.now(window).clamp(0.0, 1.0));
        let press = small.pressed.now(window);

        let model = self.model.read(cx);
        let running =
            if is_there { model.running(Some(&id)) } else { model.state().displays.get(&id).and_then(|one| one.running.as_ref()) };
        let on = running.and_then(|running| model.now_of(running)).and_then(|now| model.recipe(&now.slot));
        // The chosen one shows what the large one does: where it would go.
        let left = model.left_over(Some(&id)).filter(|_| is_there);
        let is_empty = is_there && running.is_none() && left.is_none();
        let own = on.or_else(|| left.as_ref()?.look.as_ref().map(|(_, recipe)| recipe.clone()));
        let is_missing = own.as_ref().is_some_and(|recipe| model.is_missing(recipe));
        let sight = Sight { recipe: own.as_ref(), is_missing, is_left: left.is_some(), plays: false };
        let sight = if is_chosen { self.shown.sight(false) } else { sight };
        let text = ScreenText::new(&id, model);
        let still = Still::of(model, Some(&id)).filter(|still| is_there && !still.is_hushed);
        let has_problem = is_there && text.problem.is_some() || still.is_some();
        let tip_words = if is_there {
            let when = text.next.clone().unwrap_or_else(|| text.rhythm.clone());
            let size = format!("{} × {}", display.size.width, display.size.height);
            let said = if is_empty { "Nothing yet".to_owned() } else { format!("{}, {when}", text.title) };
            let still = still.as_ref().map(|still| format!("\n{}", still.words()[0])).unwrap_or_default();
            format!("{}, {size}\n{}{still}", display.name, text.problem.clone().unwrap_or(said))
        } else {
            let title = running.and_then(|running| model.title_of(&running.showing));
            let name = &display.name;
            let back = title.map(|title| format!(". {title} is on again once it is back")).unwrap_or_default();
            format!("{name} isn't connected{back}")
        };
        let detail = sharp(freshcoat_kit::Size::new(shape.width.into(), shape.height.into()), &self.model, window, cx);
        let small = self.top.smalls.entry(id.clone()).or_default();
        small.stands.to(f32::from(still.is_some()));
        let stands = small.stands.now(window).clamp(0.0, 1.0);
        small.inside.look(&sight, display, &self.model, cx);
        let recipe = sight.recipe.cloned().filter(|_| !small.inside.replaces());
        let inside = small.inside.over(&sight, (shape, shape), display, &self.model, window, cx);
        let tile = DisplayTile::new("picture", display, recipe, shape, &self.model).detail(detail);
        let tile = tile.ring(ring).target(target).hover(hover.max(target));
        let quiet = if is_there { 1.0 } else { 0.38 };
        let squeeze = 1.5 * press;

        let page = cx.weak_entity();
        let menu_id = id.clone();
        let body = div()
            .relative()
            .w(px(shape.width))
            .h(px(shape.height))
            .opacity(quiet)
            .child(div().absolute().inset(px(squeeze)).child(tile).children(inside));
        let menu = context_menu("menu", body)
            .items(move |_, cx| page.upgrade().map(|page| page.update(cx, |own, cx| own.display_menu(&menu_id, cx))).unwrap_or_default());
        let (over, filed, let_go, taken, hovered, pressed, clicked) =
            (id.clone(), id.clone(), id.clone(), id.clone(), id.clone(), id.clone(), id.clone());
        let picture = div()
            .id("display")
            .absolute()
            .left(px((cell - shape.width) / 2.0))
            .bottom(px(26.0 + line))
            .w(px(shape.width))
            .h(px(shape.height))
            .on_hover(cx.listener(move |own, on: &bool, _, cx| own.with_small(&hovered, cx, |small| small.hover.to(f32::from(*on)))))
            .tooltip(move |_, cx| tip(tip_words.clone()).view(cx))
            .when(is_there, |el| {
                el.cursor_pointer()
                    .on_mouse_down(gpui::MouseButton::Left, {
                        cx.listener(move |own, _, _, cx| {
                            own.with_small(&pressed, cx, |small| {
                                small.pressed.snap(1.0);
                                small.pressed.to(0.0);
                            })
                        })
                    })
                    .on_click(cx.listener(move |own, _, _, cx| own.choose_display(Some(&clicked), cx)))
                    .on_drag_move(cx.listener(move |own, event: &DragMoveEvent<WallpaperDrag>, _, cx| {
                        own.hold_over_display(&over, false, event.bounds.contains(&event.event.position), cx);
                    }))
                    .on_drag_move(cx.listener(move |own, event: &DragMoveEvent<ExternalPaths>, _, cx| {
                        own.hold_over_display(&filed, false, event.bounds.contains(&event.event.position), cx);
                    }))
                    .on_drop(cx.listener(move |own, drag: &WallpaperDrag, _, cx| own.drop_on_display(drag, Some(&let_go), cx)))
                    .on_drop(cx.listener(move |own, files: &ExternalPaths, _, cx| {
                        cx.stop_propagation();
                        own.take_on_display(files.paths().to_vec(), Some(taken.clone()), cx);
                    }))
            })
            .child(menu);
        let words = if is_there { display.name.clone() } else { AWAY.to_owned() };
        let ink = if is_chosen && is_there { 1.0 } else { 0.62 + 0.3 * hover };
        let name = sans(14.0)
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(line))
            .h(px(18.0))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .when(is_chosen && is_there, |el| el.font_weight(FontWeight::SEMIBOLD))
            .text_color(fg().opacity(ink))
            .children(has_problem.then(|| dot(7.0)))
            .child(div().min_w_0().truncate().child(words));
        let under = (stands > 0.0).then(|| {
            let words = sans(12.0).absolute().left_0().right_0().bottom_0().h(px(LINE)).line_height(px(LINE)).text_center();
            words.truncate().text_color(fg().opacity(0.82 * ink)).opacity(stands).child(STANDS)
        });
        div()
            .id(ElementId::from(format!("small {id}")))
            .absolute()
            .left(px(x))
            .top_0()
            .w(px(cell))
            .h(px(foot + 26.0 + line))
            .child(picture)
            .child(name)
            .children(under)
            .into_any_element()
    }

    fn with_small(&mut self, id: &str, cx: &mut Context<Self>, change: impl FnOnce(&mut Small)) {
        if let Some(small) = self.top.smalls.get_mut(id) {
            change(small);
            cx.notify();
        }
    }

    /// Of one display, wherever it is clicked.
    fn display_menu(&mut self, id: &str, cx: &mut Context<Self>) -> Vec<Item> {
        let again = self.use_again_row(id, cx);
        let model = self.model.read(cx);
        // A deleted one has nothing to open.
        let showing = model.running(Some(id)).map(|running| running.showing.clone()).filter(|one| model.title_of(one).is_some());
        let Some(showing) = showing else { return again.into_iter().collect() };
        let next = model.showing(Some(id)).and_then(|now| now.next).and_then(|next| model.picture(&next.picture));
        let skip = model.skipped(Some(id)).map(|_| HomeText::skip(next.map(|next| next.name.as_str())));
        let is_many = is_each(model);
        let page = cx.weak_entity();
        let act = |f: fn(&mut Self, &str, &Showing, &mut Context<Self>)| {
            let (page, id, showing) = (page.clone(), id.to_owned(), showing.clone());
            move |_: &mut Window, cx: &mut gpui::App| _ = page.update(cx, |own, cx| f(own, &id, &showing, cx))
        };
        let mut rows = Vec::new();
        rows.extend(skip.map(|skip| {
            let act = act(|own, id, _, cx| own.change(cx, |model, cx| model.skip(Some(id), cx)));
            item(skip).icon(Icon::ForwardEnd).on_pick(act)
        }));
        let open = act(|own, _, showing, cx| match showing {
            Showing::Collection(id) => own.open(Route::Collection(id.clone()), cx),
            Showing::Picture(id) => own.wall.update(cx, |wall, cx| wall.open_studio(id, cx)),
        });
        rows.push(item(if matches!(showing, Showing::Picture(_)) { "Change it in the Studio" } else { "Open" }).on_pick(open));
        if is_many {
            let everywhere = act(|own, _, showing, cx| own.wall.update(cx, |wall, cx| wall.put_on(showing, None, cx)));
            rows.push(item("Show it on every display").on_pick(everywhere));
        }
        if let Some(again) = again {
            rows.extend([line_item(), again]);
        }
        rows
    }

    /// While macOS shows another wallpaper on its lock screen.
    fn use_again_row(&self, id: &str, cx: &Context<Self>) -> Option<Item> {
        Still::of(self.model.read(cx), Some(id)).filter(Still::can_use_again)?;
        let (page, id) = (cx.weak_entity(), id.to_owned());
        Some(item("Use Freshcoat again").on_pick(move |_, cx| {
            page.update(cx, |own, cx| own.use_lock_screen_again(Some(&id), cx)).ok();
        }))
    }
}

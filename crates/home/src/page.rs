use std::rc::Rc;

use freshcoat_kit::{Showing, Size};
use freshcoat_model::{Navigator, Route, WallpaperModel, notices, page_frame};
use freshcoat_shuffle::ShuffleWall;
use freshcoat_ui::{button, ground, lab, page, sans};
use freshcoat_wall::{
    Bands, Did, Face, Filter, HUES, Hung, Sight, Wall,
    parts::{Scroll, pt},
};
use gpui::{
    AnyView, AppContext, Context, Entity, ExternalPaths, FocusHandle, InteractiveElement, IntoElement, MouseButton, MouseMoveEvent,
    ParentElement, Render, StatefulInteractiveElement, StyleRefinement, Styled, WeakEntity, Window, canvas, div, px,
};

use crate::{
    layout::{BAR, Row, Stage},
    pane::Pane,
    row::Fits,
    tools::Tools,
};

/// Under the last piece of the wall.
const END: f64 = 56.0;
/// Scrolled up the pictures of the tools stay behind by this share.
const LAG: f32 = 0.15;

/// The wall as it hangs, and what it was hung for.
struct Hanging {
    hung: Rc<Hung>,
    width: f64,
    filter: Filter,
}

pub struct HomePage {
    pub(crate) own: WeakEntity<Self>,
    pub(crate) model: Entity<WallpaperModel>,
    pub(crate) navigator: Entity<Navigator>,
    pub(crate) focus: FocusHandle,
    pub(crate) wall: Entity<Wall>,
    pane: Entity<Pane>,
    /// The Shuffle page's own memory.
    pub(crate) dice: Entity<ShuffleWall>,
    pub(crate) tools: Tools,
    pub(crate) stage: Stage,
    pub(crate) scroll: Scroll,
    /// Where it glides to.
    pub(crate) goal: Option<f64>,
    pub(crate) is_gliding: bool,
    /// How far it can be scrolled.
    pub(crate) end: f64,
    hanging: Option<Hanging>,
    pub(crate) fits: Fits,
    /// The page is longer than its wall: no filter pulls the row away from under the pointer.
    is_held: bool,
    /// A collection that was just made and has to come into view.
    made: Option<Showing>,
}

impl HomePage {
    pub fn new(model: Entity<WallpaperModel>, navigator: Entity<Navigator>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let wall = cx.new(|cx| Wall::new(Face::Home, &model, &navigator, &focus, cx));
        cx.observe(&wall, |own, _, cx| {
            own.hanging = None;
            cx.notify();
        })
        .detach();
        cx.subscribe(&wall, |own, wall, did, cx| match did {
            Did::Pick(Showing::Collection(id)) => wall.update(cx, |wall, cx| wall.open_collection(id, cx)),
            Did::Pick(Showing::Picture(id)) => wall.update(cx, |wall, cx| wall.open_look(id, false, cx)),
            Did::Made(id) => {
                own.made = Some(Showing::Collection(id.clone()));
                cx.notify();
            }
            Did::PutOn(_) => {}
        })
        .detach();
        let pane = cx.new(|cx| Pane::new(wall.clone(), cx));
        let dice = ShuffleWall::of(&model, false, cx);
        cx.observe(&dice, |_, _, cx| cx.notify()).detach();
        cx.observe(&model, |own, _, cx| {
            own.tools.library.is_stale = true;
            cx.notify();
        })
        .detach();
        cx.observe(&navigator, |_, _, cx| cx.notify()).detach();
        cx.observe_window_activation(window, |_, _, cx| cx.notify()).detach();
        cx.on_release(|own, cx| {
            own.tools.clear(cx);
            if let Some(photo) = own.tools.studio.photo.take() {
                own.model.update(cx, |model, cx| model.put_photos_down(&[photo], cx));
            }
        })
        .detach();
        let tools = Tools::new(&model, cx);
        let size = window.viewport_size();
        Self {
            own: cx.weak_entity(),
            model,
            navigator,
            focus,
            wall,
            pane,
            dice,
            tools,
            stage: Stage::new(size.width.into(), size.height.into()),
            scroll: Scroll::default(),
            goal: None,
            is_gliding: false,
            end: 0.0,
            hanging: None,
            fits: Fits::default(),
            is_held: false,
            made: None,
        }
    }

    /// Enough of the tools is on screen for their keys to mean them.
    pub(crate) fn has_tools(&self) -> bool {
        self.scroll.y() < f64::from(self.stage.height) * 0.6
    }

    /// Something of the page's own lies over the tools at this height of the window.
    pub(crate) fn is_covered(&self, y: f32, cx: &gpui::App) -> bool {
        let is_thin = self.scroll.y() as f32 >= Row::top(&self.stage) - Row::STAYS;
        self.wall.read(cx).is_look_open() || (is_thin && y < BAR)
    }

    /// The films' reports and the open tool, for the lab.
    #[doc(hidden)]
    pub fn report(&mut self) -> String {
        self.tools.report()
    }

    #[doc(hidden)]
    pub fn tools(&self) -> &Tools {
        &self.tools
    }

    #[doc(hidden)]
    pub fn dice(&self) -> &Entity<ShuffleWall> {
        &self.dice
    }

    #[doc(hidden)]
    pub fn wall(&self) -> &Entity<Wall> {
        &self.wall
    }

    /// What hangs, and where. The one that hung before is given back when something came or went.
    fn hang(&mut self, width: f64, cx: &mut Context<Self>) -> (Rc<Hung>, Option<Rc<Hung>>) {
        let wall = self.wall.read(cx);
        let filter = wall.memory.filter.clone();
        if let Some(there) = self.hanging.as_ref().filter(|there| there.width == width && there.filter == filter) {
            return (there.hung.clone(), None);
        }
        let bands = Bands::new(width);
        let hung = Rc::new(bands.hang(wall.shelf.covers(&filter), wall.shelf.items(&filter)));
        let has = |hue| {
            let with = Filter { hue: Some(hue), ..filter.clone() };
            !wall.shelf.covers(&with).is_empty() || !wall.shelf.items(&with).is_empty()
        };
        self.fits = Fits { hues: HUES.map(has), is_empty: wall.shelf.is_empty() };
        self.hanging = Some(Hanging { hung: hung.clone(), width, filter });
        let before = self.pane.read(cx).hung.clone();
        let is_other = before.pieces.len() != hung.pieces.len();
        (hung, is_other.then_some(before))
    }

    /// Scrolls, and hands the wall over to its pane. Returns where the wall begins on the page.
    fn follow_page(&mut self, row: &Row, size: Size, window: &mut Window, cx: &mut Context<Self>) -> (f64, f64) {
        let side = f64::from(row.side);
        let (top, width) = (f64::from(Row::wall_top(&self.stage)), size.width - 2.0 * side);
        let (hung, before) = self.hang(width, cx);
        let own_end = (top + hung.height.max(NOTHING) + END - size.height).max(0.0);
        let stays = f64::from(Row::top(&self.stage) - Row::STAYS);
        let is_thin = self.scroll.y() >= stays;
        self.is_held = (self.is_held || (is_thin && before.is_some())) && self.scroll.y() > own_end;
        self.end = if self.is_held { own_end.max(stays) } else { own_end };
        let end = self.end;
        // The first one that stays keeps its place under a hand that filters. At the top the page itself does.
        let bar = f64::from(Row::STAYS + Row::HEIGHT);
        let y = self.scroll.y() - top;
        if let Some(before) = before
            && y + bar > 0.0
            && let Some(down) = before.keeps(&hung, y + bar, y + size.height)
        {
            let down = (self.scroll.y() + down).clamp(if is_thin { stays.min(end) } else { 0.0 }, end) - self.scroll.y();
            self.scroll.shift(down);
            self.wall.update(cx, |wall, _| wall.shift(down));
        }
        if let Some(place) = self.made.take().and_then(|made| hung.place(&made)) {
            let middle = top + place.y + place.height / 2.0 - size.height / 2.0;
            self.scroll.go(middle.clamp(0.0, end));
        }
        self.scroll.step(window);
        self.scroll.hold(end);
        self.is_gliding &= self.goal.is_some_and(|goal| (goal.min(end) - self.scroll.y()).abs() > 0.5);
        let scroll = &mut self.scroll;
        self.wall.update(cx, |wall, cx| {
            wall.hang(hung.clone());
            wall.scroll_at_edges(scroll, end, window, cx);
        });
        let scrolled = self.scroll.y();
        let covered = if scrolled as f32 >= Row::top(&self.stage) - Row::STAYS { f64::from(BAR) } else { 0.0 };
        let sight = Sight { at: (side, top - scrolled), window: size, covered };
        self.pane.update(cx, |pane, cx| {
            if pane.show(&hung, sight) {
                cx.notify();
            }
        });
        (top, hung.height)
    }

    /// In place of a wall that has nothing to show.
    fn instead(&self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let filter = self.wall.read(cx).memory.filter.clone();
        let hung = &self.hanging.as_ref()?.hung;
        if !hung.pieces.is_empty() {
            return None;
        }
        let (line, label) = if self.fits.is_empty {
            let label = if self.tools.open == crate::Tool::Shuffle { "Another one" } else { "Shuffle something" };
            ("What you save shows up here.".to_owned(), label)
        } else {
            (filter.nothing(), "Show everything")
        };
        let is_empty = self.fits.is_empty;
        let does = cx.listener(move |own, _, _, cx| {
            if !is_empty {
                own.show_everything(cx);
            } else if own.tools.open == crate::Tool::Shuffle {
                own.another(cx);
                own.glide_to(0.0, cx);
            } else {
                own.open_tool(crate::Tool::Shuffle, cx);
                own.glide_to(0.0, cx);
            }
        });
        let words = sans(17.0).text_color(freshcoat_ui::muted()).child(line);
        Some(
            div()
                .absolute()
                .inset_0()
                .pt(px(64.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(18.0))
                .child(words)
                .child(button("instead", label).on_click(does)),
        )
    }
}

/// So high is what stands there when nothing hangs.
const NOTHING: f64 = 220.0;

impl Render for HomePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_current = *self.navigator.read(cx).current() == Route::Home;
        // A text field that was left has let go of the keys.
        if is_current && window.focused(cx).is_none() {
            window.focus(&self.focus, cx);
        }
        // Back from the Shuffle page nothing has to stay for it any more.
        let taste = self.model.read(cx).taste().clone();
        self.dice.update(cx, |wall, _| {
            wall.be_ready(&taste);
            wall.stays_put &= !is_current;
        });
        let view = window.viewport_size();
        let size = Size::new(f32::from(view.width).into(), f32::from(view.height).into());
        self.stage = Stage::new(size.width as f32, size.height as f32);
        let (stage, row) = (self.stage, Row::new(size.width as f32));
        let (top, high) = self.follow_page(&row, size, window, cx);

        let scrolled = self.scroll.y() as f32;
        let is_seen = scrolled < stage.height && !self.wall.read(cx).is_covered();
        self.tools.shuffle.follow(self.dice.read(cx));
        self.tools.library.follow(self.model.read(cx), is_seen && self.tools.library.big.film.has_frame());
        let is_front = is_current && (window.is_window_active() || lab::is_driven());
        let frame = self.tools.step(stage, is_seen, is_front, window, cx);
        self.remember_tool(cx);
        if !cx.has_active_drag() {
            self.tools.studio.holds.show(false);
        }
        let leaves = (scrolled / stage.height).clamp(0.0, 1.0);
        let tools = is_seen.then(|| self.stage(&frame, scrolled * LAG, leaves, window, cx));
        let instead = self.instead(cx);
        let bar = self.row(&stage, &row, window, cx);
        let (large, chosen, inset) =
            self.wall.update(cx, |wall, cx| (wall.large(size, window, cx), wall.bar(size, window, cx), wall.notice_inset(size)));

        let side = f64::from(row.side);
        let mut whole = StyleRefinement::default();
        whole.size.width = Some(pt(size.width - 2.0 * side).into());
        whole.size.height = Some(pt(high).into());
        let pane = AnyView::from(self.pane.clone()).cached(whole);
        let place = div().absolute().left(pt(side)).top(pt(top)).w(pt(size.width - 2.0 * side)).h(pt(high.max(NOTHING)));
        let wall = self.wall.clone();
        let content = div()
            .relative()
            .w_full()
            .h(pt((top + high.max(NOTHING) + END).max(self.end + size.height)))
            .children(tools)
            .child(place.child(pane).children(instead));
        let scroller = div()
            .id("scroll")
            .absolute()
            .inset_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll.handle)
            .on_scroll(cx.listener(|own, _, _, cx| {
                own.scroll.stop();
                own.is_gliding = false;
                let now = own.tools.clock();
                own.tools.aim.scrolled(now);
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Left, move |event, _, cx| wall.update(cx, |wall, _| wall.begin_drawing(event)))
            .child(content);
        let own = self.own.clone();
        let pointer = canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == gpui::DispatchPhase::Capture {
                        let (x, y) = (f32::from(event.position.x), f32::from(event.position.y));
                        own.update(cx, |own, cx| own.point(x, y, event.pressed_button.is_some(), cx)).ok();
                    }
                });
            },
        );
        let frame = page_frame(&self.model, &self.navigator, cx)
            .no_back()
            .wash(None)
            .notice_inset(inset)
            .child(scroller)
            .child(bar)
            .children(chosen);
        page()
            .id("home")
            .bg(ground())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .on_hover(cx.listener(|own, is_over: &bool, _, cx| {
                if !is_over {
                    own.tools.aim.left();
                    cx.notify();
                }
            }))
            .on_drag_move::<ExternalPaths>(cx.listener(|own, event, _, cx| own.hold_files(event, cx)))
            .on_drop::<ExternalPaths>(cx.listener(|own, files, window, cx| own.drop_files(files, window, cx)))
            .child(frame)
            .children(large.map(|large| div().absolute().inset_0().child(large).child(notices(&self.model, inset))))
            .child(pointer.absolute().size_0())
    }
}

//! One frame of the page: where it is scrolled to, what hangs, and everything over it.

use std::rc::Rc;

use freshcoat_kit::{Showing, Size};
use freshcoat_model::{Section, page_frame, tip_on};
use freshcoat_ui::{fg, lab, page};
use freshcoat_wall::{Key, Piece, Sight, parts::pt};
use gpui::{
    AnyElement, Context, DragMoveEvent, ExternalPaths, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div,
};

use crate::{
    bar::covered,
    layout::Layout,
    page::LibraryPage,
    sections::{Mark, Plan, Shelves},
    top::{Row, size_of},
};

/// Under the last row.
const END: f64 = 56.0;

impl LibraryPage {
    /// What hangs where. Counted out again when the library, the filter or the width is another one; then what hung before is
    /// given back as well, when it was something else.
    pub(crate) fn hang(&mut self, width: f64, cx: &mut Context<Self>) -> (Rc<Plan>, Option<Rc<Plan>>, bool) {
        let filter = self.wall.read(cx).memory.filter.clone();
        let wide = width.to_bits();
        if let Some((epoch, other, of, plan)) = &self.plan
            && (*epoch, *of) == (self.epoch, wide)
            && *other == filter
        {
            return (plan.clone(), None, false);
        }
        let wall = self.wall.read(cx);
        let shelves = Shelves::of(&wall.shelf, &filter);
        self.heads.count(wall, &shelves);
        let plan = Rc::new(Plan::new(&shelves, width));
        let before = self.plan.replace((self.epoch, filter.clone(), wide, plan.clone()));
        let is_filtered_anew = before.as_ref().is_some_and(|(_, other, ..)| *other != filter);
        let before = before.filter(|(_, _, of, _)| *of == wide).map(|(.., plan)| plan).filter(|before| plan.is_other(before));
        (plan, before, is_filtered_anew)
    }

    /// Where the page has to be scrolled to for a section.
    fn way_to(&self, section: Section, plan: &Plan, layout: &Layout, foot: f64) -> f64 {
        let head = |mark: Mark| plan.place(mark).map_or(0.0, |place| foot + place.y - Layout::BAR - 46.0);
        match section {
            Section::Top => 0.0,
            Section::Collections => head(Mark::Collections),
            Section::Pictures | Section::Photos => head(Mark::Pictures),
            // Its rows are part of the top; in a low window they can stand below the edge.
            Section::Screens => {
                let end = self.top.end_of(&[Row::Screens, Row::Displays], layout).unwrap_or(0.0);
                (end + 40.0 - layout.window.height).max(0.0)
            }
        }
    }

    /// Scrolls, and says where the wall begins on the page and how high the page is.
    fn follow_page(&mut self, layout: &Layout, moves: bool, window: &mut Window, cx: &mut Context<Self>) -> (Rc<Plan>, bool, f64, f64) {
        let (plan, before, is_filtered) = self.hang(layout.width, cx);
        let foot = layout.foot(self.top.high) + Layout::UNDER;
        // Out of sight, the top gets higher or lower without moving what you look at.
        let is_away = self.scroll.y() > f64::from(self.foot.target()) - Layout::BAR;
        if !moves || is_away || self.foot.target() == 0.0 {
            let by = foot - f64::from(self.foot.target());
            if by != 0.0 {
                self.foot.snap(foot as f32);
                if moves && is_away {
                    self.scroll.shift(by);
                }
            }
        } else {
            self.foot.to(foot as f32);
        }
        let foot = f64::from(self.foot.now(window));
        // A section can always be scrolled up to the bar, also a short one.
        let last = plan.place(Mark::Pictures).map_or(0.0, |place| foot + place.y - Layout::BAR - 46.0);
        let height = (foot + plan.hung.height + END).max(if self.goes_down(&plan) { last + layout.window.height } else { 0.0 });
        let end = (height - layout.window.height).max(0.0);

        let y = self.scroll.y() - foot;
        if let Some(before) = &before
            && !is_filtered
            && y + Layout::BAR > 0.0
            && let Some(down) = before.hung.keeps(&plan.hung, y + Layout::BAR, y + layout.window.height)
        {
            let down = (self.scroll.y() + down).clamp(0.0, end) - self.scroll.y();
            self.scroll.shift(down);
            self.wall.update(cx, |wall, _| wall.shift(down));
            self.marks.shift(down);
        }
        if let Some((section, glides)) = self.goes.take() {
            let to = self.way_to(section, &plan, layout, f64::from(self.foot.target())).clamp(0.0, end);
            if glides {
                self.scroll.go(to)
            } else {
                self.scroll.set(to)
            }
            if section == Section::Screens {
                self.points.snap(1.0);
                self.points.to(0.0);
            }
        }
        // Something new, or what the arrow keys went on to under a large picture.
        let (target, is_open) = self.wall.update(cx, |wall, _| (wall.memory.target.take(), wall.is_look_open()));
        if let Some(place) = target.and_then(|target| plan.hung.place(&target)) {
            let (top, bottom) = (foot + place.min_y() - self.scroll.y(), foot + place.max_y() - self.scroll.y());
            if top < Layout::BAR + 12.0 || bottom > layout.window.height - 24.0 {
                let to = (foot + place.mid_y() - (layout.window.height + Layout::BAR) / 2.0).clamp(0.0, end);
                if is_open {
                    self.scroll.stop();
                    self.scroll.set(to);
                } else {
                    self.scroll.go(to);
                }
            }
        }
        self.scroll.step(window);
        self.scroll.hold(end);
        let (scroll, hung) = (&mut self.scroll, plan.hung.clone());
        self.wall.update(cx, |wall, cx| {
            wall.hang(hung);
            wall.scroll_at_edges(scroll, end, window, cx);
        });
        (plan, before.is_some(), foot, height)
    }

    /// Whether there is enough under the pictures' heading that it may stand at the bar.
    fn goes_down(&self, plan: &Plan) -> bool {
        !plan.hung.pieces.is_empty() && plan.place(Mark::Add).zip(plan.place(Mark::New)).is_some_and(|(add, new)| add.y > new.y)
    }

    fn press(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if Key::of(&event.keystroke) == Some(Key::Escape) && cx.has_active_drag() {
            // The wall lets it fly back.
            self.wall.update(cx, |wall, cx| wall.press(Key::Escape, event.is_held, cx));
            self.held.display = None;
            (self.held.has_files, self.held.is_over_cover) = (false, false);
            cx.notify();
            return cx.stop_propagation();
        }
        // Not while a name is typed.
        if !self.focus.is_focused(window) {
            return;
        }
        let key = Key::of(&event.keystroke);
        if let Some(key) = key
            && self.wall.update(cx, |wall, cx| wall.press(key, event.is_held, cx))
        {
            return cx.stop_propagation();
        }
        if self.wall.read(cx).is_look_open() || event.is_held {
            return;
        }
        let is_plain = !event.keystroke.modifiers.modified();
        if key == Some(Key::Escape) && self.shown.is_picked() {
            self.pick(None, cx);
            cx.stop_propagation();
        } else if is_plain && event.keystroke.key == "enter" && self.shown.is_picked() && self.wall.read(cx).memory.is_idle() {
            self.put_on(cx);
            cx.stop_propagation();
        }
    }

    /// What the tips of the page are about: the first collection, and the first picture.
    fn tip_places(&self, plan: &Plan, sight: Sight) -> Vec<AnyElement> {
        let first = |is_it: fn(&Piece) -> bool| plan.hung.pieces.iter().find(|(piece, _)| is_it(piece)).map(|(_, place)| *place);
        let cover = first(|piece| matches!(piece, Piece::Collection(_)));
        let picture = first(|piece| matches!(piece, Piece::Picture(_)));
        [("library/pick", cover), ("library/menu", picture)]
            .into_iter()
            .filter_map(|(id, place)| {
                let place = place?;
                let at = place.y + sight.at.1;
                let is_seen = at > sight.covered.max(120.0) && at + place.height < sight.window.height;
                let own = div().w(pt(place.width)).h(pt(place.height));
                let tip = tip_on(id, (&self.model, &self.navigator), own).shown(is_seen);
                Some(div().absolute().left(pt(place.x)).top(pt(place.y)).child(tip).into_any_element())
            })
            .collect()
    }
}

impl Render for LibraryPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let size = size_of(window);
        let layout = Layout::new(size);
        self.follow_drag(cx);
        // Only the window changed: everything is at its place at once.
        let moves = std::mem::replace(&mut self.room, (size.width, size.height)) == (size.width, size.height);
        if window.focused(cx).is_none() && (window.is_window_active() || lab::is_driven()) {
            window.focus(&self.focus, cx);
        }
        self.know(&layout, cx);
        let (plan, is_other, foot, height) = self.follow_page(&layout, moves, window, cx);
        let much = self.has_bar(&layout);
        let sight = Sight { at: (layout.side, foot - self.scroll.y()), window: size, covered: covered(much, size) };

        let is_covered = self.wall.read(cx).is_covered();
        let mut content = Vec::new();
        let mut over = Vec::new();
        if !is_covered {
            if self.scroll.y() < layout.foot(self.top.high) {
                content.extend(self.top(&layout, moves, window, cx));
            } else {
                self.top.place = self.top.hidden();
            }
            let marks = self.marks(&plan, is_other, sight, window, cx);
            let (pieces, drawn) = self.wall.update(cx, |wall, cx| (wall.pieces(sight, window, cx), wall.drawn(window, cx)));
            let tips = self.tip_places(&plan, sight);
            let lights = self.lights(&plan, window);
            let wall = div()
                .id("wall")
                .absolute()
                .left(pt(layout.side))
                .top(pt(foot))
                .w(pt(layout.width))
                .h(pt(plan.hung.height))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|own, _, _, cx| own.change(cx, |model, cx| model.know_tip("library/menu", cx))),
                )
                .children(tips)
                .children(marks)
                .children(lights)
                .children(pieces)
                .children(drawn);
            content.push(wall.into_any_element());
            over = self.bar(&layout, window, cx);
            over.extend(self.drop_words(&plan, sight, window).map(IntoElement::into_any_element));
        }
        let (large, chosen) = self.wall.update(cx, |wall, cx| (wall.large(size, window, cx), wall.bar(size, window, cx)));
        let (is_open, inset) = {
            let wall = self.wall.read(cx);
            (wall.is_look_open(), wall.notice_inset(size))
        };
        let begins = self.wall.clone();
        let scroller = div()
            .id("scroll")
            .absolute()
            .inset_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll.handle)
            .on_scroll(cx.listener(|own, _, _, cx| {
                own.scroll.stop();
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Left, move |event, _, cx| begins.update(cx, |wall, _| wall.begin_drawing(event)))
            .child(div().relative().w_full().h(pt(height)).children(content));
        let frame = page_frame(&self.model, &self.navigator, cx).wash(self.shown.recipe.clone()).light(1.7).notice_inset(inset);
        let frame = if is_open { frame.no_back() } else { frame };
        page()
            .text_color(fg())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::press))
            .capture_any_mouse_down(cx.listener(|own, _, _, cx| own.stop_new(cx)))
            .on_drag_move(cx.listener(|own, event: &DragMoveEvent<ExternalPaths>, _, cx| own.hold_files(event.event.position, cx)))
            .on_drop(cx.listener(|own, files: &ExternalPaths, _, cx| own.take(files.paths().to_vec(), cx)))
            .child(frame.child(scroller).children(over).children(chosen).children(large))
    }
}

/// For the lab and the tests.
impl LibraryPage {
    #[doc(hidden)]
    pub fn hung(&self) -> Vec<Showing> {
        self.plan.as_ref().map(|(.., plan)| plan.hung.pieces.iter().map(|(piece, _)| piece.showing()).collect()).unwrap_or_default()
    }

    /// Where it was sent to and hasn't gone yet.
    #[doc(hidden)]
    pub fn take_goes(&mut self) -> Option<(Section, bool)> {
        self.goes.take()
    }

    /// Hangs it for a window of this size without drawing anything.
    #[doc(hidden)]
    pub fn hang_for(&mut self, size: Size, cx: &mut Context<Self>) -> Rc<Plan> {
        self.hang(Layout::new(size).width, cx).0
    }
}

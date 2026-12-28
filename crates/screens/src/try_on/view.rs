//! The panel over the real desktop: name and actions on top, what you can flip through below.

use std::rc::Rc;

use freshcoat_ui::{FADE, Follow, Icon, Many, Presence, SNAPPY, muted, panel, poster, sans, theme};
use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, SharedString, Styled, Task, Window, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind,
    WindowOptions, div, point, prelude::FluentBuilder, px, size,
};

use super::{
    key_button::{KeyButton, Words},
    looks::{COLLECTION, CollectionTile, LARGE, LookTile, RING, ROW, TILE},
    session::TryOnSession,
};
use crate::{
    cross::{From, cross, shown_at},
    display::dot,
    pictures::slots,
    strip::{Strip, centered, row},
};

pub const WIDTH: f32 = 1040.0;
/// Around the panel, for its shadow.
pub const MARGIN: f32 = 80.0;
/// Of the panel's window.
pub const HEIGHT: f32 = 380.0;
const PADDING: f32 = 20.0;
const TOP: f32 = 60.0;
/// From the top row to the pictures. The row is a little higher than what it shows, for the ring.
const BELOW: f32 = 18.0 - RING;
const GAP: f32 = 10.0;

pub struct TryOnView {
    session: Entity<TryOnSession>,
    /// Left free on either side when the window is narrow.
    beside: f32,
    focus: FocusHandle,
    there: Presence,
    /// How much of it leaves by fading. It comes with a spring.
    gone: Follow,
    height: Follow,
    looks: Strip,
    /// How far each picture is the chosen one.
    on: Many<usize>,
    into: Strip,
    choice: Many<usize>,
    choosing: Follow,
    centered: (Option<usize>, Option<usize>, f32),
    widths: Option<[Follow; 3]>,
    _hears: gpui::Subscription,
}

impl TryOnView {
    pub fn new(session: Entity<TryOnSession>, cx: &mut Context<Self>) -> Self {
        let own = session.read(cx);
        let mut on = Many::new(SNAPPY);
        on.snap(own.index(), 1.0);
        Self {
            focus: cx.focus_handle(),
            beside: 24.0,
            there: Presence::entering(SNAPPY),
            gone: Follow::new(0.0, FADE),
            height: Follow::new(Self::high(own), SNAPPY),
            looks: Strip::default(),
            on,
            into: Strip::default(),
            choice: Many::new(FADE),
            choosing: Follow::new(f32::from(own.is_choosing()), FADE),
            centered: (None, None, 0.0),
            widths: None,
            _hears: cx.observe(&session, |_, _, cx| cx.notify()),
            session,
        }
    }

    pub fn session(&self) -> &Entity<TryOnSession> {
        &self.session
    }

    /// Another try-on in the same panel.
    pub(super) fn look_at(&mut self, session: Entity<TryOnSession>, cx: &mut Context<Self>) {
        self._hears = cx.observe(&session, |_, _, cx| cx.notify());
        self.on = Many::new(SNAPPY);
        self.on.snap(session.read(cx).index(), 1.0);
        self.centered = (None, None, 0.0);
        self.session = session;
        cx.notify();
    }

    fn high(session: &TryOnSession) -> f32 {
        let has_row = session.is_choosing() || session.looks().len() > 1;
        PADDING * 2.0 + TOP + if has_row { BELOW + ROW - RING } else { 0.0 }
    }

    fn act(&self, change: impl Fn(&mut TryOnSession, &mut Context<TryOnSession>) + 'static) -> impl Fn(&mut App) + 'static {
        let session = self.session.clone();
        move |cx| session.update(cx, |session, cx| change(session, cx))
    }

    fn press(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keys = &event.keystroke.modifiers;
        if keys.platform || keys.alt || keys.control {
            return;
        }
        let (key, again) = (event.keystroke.key.as_str(), event.is_held);
        let is_ours = self.session.update(cx, |session, cx| {
            match key {
                "escape" => session.escape(cx),
                "enter" if !again => session.confirm(cx),
                "left" => session.step(-1, cx),
                "right" => session.step(1, cx),
                "a" if !again && !session.is_choosing() => session.choose(cx),
                _ => return false,
            }
            true
        });
        if is_ours {
            cx.stop_propagation();
        }
    }

    // Name and actions ------------------------------------------------------------------------------------------------

    fn actions(&mut self, window: &mut Window, cx: &mut Context<Self>) -> (f32, Div) {
        let session = self.session.read(cx);
        let choosing = session.is_choosing();
        let back = session.before().map_or_else(|| "the old one".into(), |before| shortened(before, 22));
        let words = [
            Words::key(if choosing { "Not now".into() } else { format!("Put {back} back") }, "esc"),
            match session.added() {
                Some(added) => Words { text: shortened(added, 30).into(), key: None, sign: Some(Icon::Checkmark) },
                None => Words::key("Add to a collection", "A"),
            },
            Words::key("Leave it on", "return"),
        ];
        let wanted = [0, 1, 2].map(|i| words[i].width(window));
        let widths = self.widths.get_or_insert_with(|| wanted.map(|width| Follow::new(width, SNAPPY)));
        let mut now = [0.0; 3];
        for (i, width) in widths.iter_mut().enumerate() {
            width.to(wanted[i]);
            now[i] = width.now(window);
        }
        // While you choose a collection the first button stands where the last one was.
        // It sets off when the others are nearly gone, so words never run over words.
        let rest = (1.0 - self.choosing.at()).clamp(0.0, 1.0);
        let (slid, there) = ((rest / 0.7).min(1.0), ((rest - 0.55) / 0.45).max(0.0));
        let others = now[1] + now[2] + GAP * 2.0;
        let (escape, choose, leave) = (self.act(TryOnSession::escape), self.act(TryOnSession::choose), self.act(TryOnSession::leave_it_on));
        let [first, second, third] = words;
        let button = |id: &'static str, words: Words, width: f32, is_main: bool, act: Box<dyn Fn(&mut App)>| KeyButton {
            id,
            words,
            width,
            is_main,
            on_click: Box::new(move |_, _, cx| act(cx)),
        };
        let row = div()
            .relative()
            .flex_none()
            .w(px(now[0] + others * slid))
            .h(px(38.0))
            .when(there > 0.0, |el| {
                el.child(
                    div()
                        .absolute()
                        .right_0()
                        .flex()
                        .gap(px(GAP))
                        .opacity(there)
                        .child(button("add", second, now[1], false, Box::new(choose)))
                        .child(button("leave", third, now[2], true, Box::new(leave))),
                )
            })
            .child(div().absolute().left_0().child(button("back", first, now[0], false, Box::new(escape))));
        (wanted[0] + if choosing { 0.0 } else { wanted[1] + wanted[2] + GAP * 2.0 }, row)
    }

    fn words(&self, room: f32, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let session = self.session.read(cx);
        let name = SharedString::from(session.look().name.clone());
        let line = session.line(session.model().read(cx));
        let fit = |name: &SharedString| (name.chars().count() as f32 * 24.0).min(room);
        let said = |(failed, line): &(bool, SharedString)| {
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .when(*failed, |el| el.child(dot()))
                .child(sans(14.0).min_w_0().truncate().text_color(muted()).child(line.clone()))
        };
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(cross("name", name, From::Left, |name| poster(name.clone(), 34.0, 118.0).fit(fit(name)), window, cx))
            .child(cross("line", line, From::Fills, said, window, cx))
    }

    // The lower row -----------------------------------------------------------------------------------------------------

    fn look_strip(&mut self, room: f32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let session = self.session.read(cx);
        let (count, index) = (session.looks().len(), session.index());
        // Few pictures share the width evenly, many scroll.
        let gaps = count.saturating_sub(1) as f32;
        let free = room - gaps * TILE.0 - LARGE.0 - RING * 2.0;
        let gap = if gaps > 5.0 { (free / gaps).max(18.0) } else { 24.0 };
        let keys: Vec<usize> = self.on.keys().copied().collect();
        for key in keys {
            if key != index {
                self.on.leave(&key, 0.0);
            }
        }
        self.on.enter(index, 0.0, 1.0);
        let on: Vec<f32> = (0..count).map(|i| self.on.now(&i, window).unwrap_or(0.0)).collect();
        let grown = LARGE.0 + RING * 2.0 - TILE.0;
        let places = row(on.iter().map(|on| TILE.0 + grown * on), 0.0, gap);
        let content = places.last().map_or(0.0, |(left, width)| left + width);
        // Where it will be, not where it is on its way.
        let at_rest = (index as f32 * (TILE.0 + gap), TILE.0 + grown);
        let whole = gaps * (TILE.0 + gap) + TILE.0 + grown;
        if self.centered.0 != Some(index) || self.centered.2 != room {
            self.looks.go(centered(at_rest, room, whole), self.centered.0.is_none() || self.centered.2 != room);
            self.centered.0 = Some(index);
        }
        let looks: Rc<Vec<_>> =
            Rc::new(session.looks().iter().map(|look| (SharedString::from(look.name.clone()), look.recipe.clone())).collect());
        let (model, own) = (session.model().clone(), self.session.clone());
        let tile = move |i: usize| {
            let own = own.clone();
            LookTile {
                index: i,
                name: looks[i].0.clone(),
                recipe: looks[i].1.clone(),
                on: on[i],
                model: model.clone(),
                on_pick: Rc::new(move |i, _, cx| own.update(cx, |session, cx| session.go(i, cx))),
            }
            .into_any_element()
        };
        self.looks.view((room, ROW), content.max(whole), &places, Rc::new(tile), |_, el| el, None, window).into_any_element()
    }

    fn collection_strip(&mut self, room: f32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let session = self.session.read(cx);
        let (choice, model) = (session.choice(), session.model().read(cx));
        let tiles = model.collections().iter().map(|collection| {
            let mut slots = slots(&freshcoat_kit::Showing::Collection(collection.id.clone()), model);
            slots.truncate(3);
            let note = session.is_in(collection).then(|| SharedString::from("in it already"));
            (Some(collection.id.clone()), SharedString::from(collection.name.clone()), note, slots)
        });
        let tiles: Rc<Vec<_>> = Rc::new(tiles.chain([(None, "New collection".into(), None, Vec::new())]).collect());
        let keys: Vec<usize> = self.choice.keys().copied().collect();
        for key in keys {
            if key != choice {
                self.choice.leave(&key, 0.0);
            }
        }
        self.choice.enter(choice, 0.0, 1.0);
        let on: Vec<f32> = (0..tiles.len()).map(|i| self.choice.now(&i, window).unwrap_or(0.0)).collect();
        let places = row(tiles.iter().map(|_| COLLECTION), 0.0, 14.0);
        let content = places.last().map_or(0.0, |(left, width)| left + width);
        if self.centered.1 != Some(choice) || self.centered.2 != room {
            self.into.go(centered(places[choice.min(tiles.len() - 1)], room, content), self.centered.1.is_none());
            self.centered.1 = Some(choice);
        }
        let (model, own) = (session.model().clone(), self.session.clone());
        let tile = move |i: usize| {
            let (own, (id, title, note, slots)) = (own.clone(), tiles[i].clone());
            CollectionTile {
                index: i,
                title,
                note,
                slots,
                on: on[i],
                model: model.clone(),
                on_pick: Rc::new(move |_, _, cx| own.update(cx, |session, cx| session.add(id.as_deref(), cx))),
            }
            .into_any_element()
        };
        self.into.view((room, ROW), content, &places, Rc::new(tile), |_, el| el, None, window).into_any_element()
    }
}

/// "The arch over the bay…"
fn shortened(text: &str, length: usize) -> String {
    if text.chars().count() <= length {
        return text.to_owned();
    }
    let kept: String = text.chars().take(length - 1).collect();
    format!("{}…", kept.trim())
}

impl Focusable for TryOnView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for TryOnView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let session = self.session.read(cx);
        let (choosing, has_looks, high) = (session.is_choosing(), session.looks().len() > 1, Self::high(session));
        self.gone.to(f32::from(session.end().is_some()));
        self.choosing.to(f32::from(choosing));
        self.height.to(high);
        let (there, gone, height) = (self.there.now(window), self.gone.now(window), self.height.now(window));
        let chosen = self.choosing.now(window);
        let width = WIDTH.min(f32::from(window.viewport_size().width) - self.beside * 2.0);
        let room = width - PADDING * 2.0;
        let (taken, actions) = self.actions(window, cx);
        let words = self.words(room - taken - 24.0, window, cx);
        let looks = (has_looks && chosen < 1.0).then(|| self.look_strip(room, window, cx));
        let into = if chosen > 0.0 { Some(self.collection_strip(room + 6.0, window, cx)) } else { None };
        if chosen == 0.0 {
            self.centered.1 = None;
        }
        self.centered.2 = room;
        let lower = |left: f32, there: f32, strip: AnyElement| {
            div().absolute().top(px(PADDING + TOP + BELOW)).left(px(left)).opacity(shown_at(there)).child(strip)
        };
        div()
            .track_focus(&self.focus)
            .key_context("TryOn")
            .on_key_down(cx.listener(Self::press))
            .relative()
            .top(px(14.0 * (1.0 - there) + 14.0 * gone))
            .opacity((there * (1.0 - gone)).clamp(0.0, 1.0))
            .occlude()
            .child(
                panel()
                    .strong()
                    .radius(26.0)
                    .w(px(width))
                    .h(px(height))
                    .child(
                        div()
                            .absolute()
                            .top(px(PADDING))
                            .left(px(PADDING))
                            .right(px(PADDING))
                            .h(px(TOP))
                            .flex()
                            .items_center()
                            .gap(px(24.0))
                            .child(words)
                            .child(actions),
                    )
                    .children(looks.map(|strip| lower(PADDING, 1.0 - chosen, strip)))
                    .children(into.map(|strip| lower(PADDING - 3.0, chosen, strip))),
            )
    }
}

/// What fills the panel's own window: nothing but the panel, at the bottom.
pub struct PanelRoot {
    pub view: Entity<TryOnView>,
}

impl PanelRoot {
    /// Its window, not on screen yet.
    pub fn open(session: &Entity<TryOnSession>, cx: &mut App) -> Task<gpui::Result<WindowHandle<Self>>> {
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(WIDTH + MARGIN * 2.0), px(HEIGHT)));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            focus: false,
            show: false,
            kind: WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            window_background: WindowBackgroundAppearance::Transparent,
            inactive_frame_interval: None,
            low_power_frame_interval: None,
            thermal_frame_interval: None,
            ..Default::default()
        };
        let session = session.clone();
        cx.open_window(options, move |window, cx| {
            let view = cx.new(|cx| TryOnView { beside: MARGIN, ..TryOnView::new(session, cx) });
            window.focus(&view.focus_handle(cx), cx);
            cx.new(|_| Self { view })
        })
    }
}

impl Render for PanelRoot {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .font_family(theme::SANS)
            .text_size(px(14.0))
            .text_color(theme::fg())
            .flex()
            .flex_col()
            .justify_end()
            .items_center()
            .pb(px(MARGIN))
            .child(self.view.clone())
    }
}

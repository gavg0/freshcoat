//! What was deleted lately: a few of them on the page, and a page with all of them.

use std::collections::HashMap;

use freshcoat_kit::Date;
use freshcoat_model::{Detail, Gone, WallpaperModel, picture};
use freshcoat_ui::{
    FADE, Follow, Icon, Many, SNAPPY, button, fg, ground, look, panel, picture_edge, sans, space, text, touch, wire, wire_silent,
};
use gpui::{
    AnyElement, Context, Entity, EventEmitter, FocusHandle, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use super::{
    licences::Close,
    parts::{PAD, row, swap},
};

/// So many show themselves on the page.
const FEW: usize = 5;
const GAP: f32 = 14.0;
/// No tile is narrower.
const TILE: f32 = 210.0;
const CAPTION: f32 = 52.0;

/// Somebody wants to see all of them.
pub struct OpenDeleted;

pub struct Few {
    model: Entity<WallpaperModel>,
}

impl EventEmitter<OpenDeleted> for Few {}

impl Few {
    pub fn new(model: Entity<WallpaperModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self { model }
    }
}

/// "Last day", "27 days left"
fn left(days: i64) -> String {
    if days <= 1 { "Last day".into() } else { format!("{days} days left") }
}

fn note(gone: &[Gone], now: Date) -> String {
    let next = gone.iter().map(|one| one.days_left(now)).min().unwrap_or(1);
    let when = if next <= 1 { "tomorrow".to_owned() } else { format!("in {next} days") };
    match gone.len() {
        0 => "What you delete waits here for 30 days".into(),
        1 => format!("One waits here. It goes for good {when}."),
        many => format!("{many} wait here. Each goes for good after 30 days, the next one {when}."),
    }
}

impl Render for Few {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.model.read(cx);
        let gone = model.recently_deleted();
        let looks: Vec<_> = gone.iter().take(FEW).map(|one| (one.id().to_owned(), model.look_of(one).cloned())).collect();
        let more = gone.len().saturating_sub(looks.len());
        let control = button("deleted-all", if gone.len() == 1 { "Look at it" } else { "Look through them" })
            .small()
            .on_click(cx.listener(|_, _, _, cx| cx.emit(OpenDeleted)));
        let control = div().when(!gone.is_empty(), |el| el.child(control));
        let (own, now) = touch("deleted-few", false, false, window, cx);
        let strip = div()
            .id("deleted-few")
            .flex()
            .items_center()
            .gap(px(look::STRIP_GAP))
            .opacity(0.86 + 0.14 * now.hover)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(OpenDeleted)));
        let tiles = looks.into_iter().map(|(id, look)| {
            let shown =
                picture(SharedString::from(format!("deleted-few-{id}")), &self.model, look, Detail::Small).radius(look::STRIP_RADIUS);
            div().relative().w(px(76.0)).h(px(48.0)).flex_none().child(shown).child(picture_edge(look::STRIP_RADIUS, 0.0))
        });
        let strip = wire(strip, &own, false).children(tiles).when(more > 0, |el| {
            el.child(sans(text::LABEL).pl(px(space::XS)).text_color(fg().opacity(0.68)).child(format!("and {more} more")))
        });
        panel()
            .flex()
            .flex_col()
            .gap(px(space::M))
            .p(px(PAD))
            .child(row("deleted-note", "Recently deleted", note(&gone, freshcoat_kit::now()), control))
            .when(!gone.is_empty(), |el| el.child(strip))
    }
}

#[derive(Clone, PartialEq)]
enum Asks {
    One(String),
    /// These, and nothing that is deleted while somebody makes up their mind.
    All(Vec<String>),
}

/// All of them, the last one first.
pub struct Deleted {
    model: Entity<WallpaperModel>,
    /// What is about to go for good, until somebody says so.
    asks: Option<Asks>,
    asking: Follow,
    /// Column and row of each, so the others move up when one leaves.
    across: Many<String>,
    down: Many<String>,
    seen: Many<String>,
    /// Also the ones that are on their way out.
    known: HashMap<String, (Gone, i64)>,
    scroll: ScrollHandle,
    pub focus: FocusHandle,
}

impl EventEmitter<Close> for Deleted {}

impl Deleted {
    pub fn new(model: Entity<WallpaperModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |own, _, cx| {
            own.ask_no_more(cx);
            cx.notify();
        })
        .detach();
        Self {
            model,
            asks: None,
            asking: Follow::new(0.0, FADE),
            across: Many::new(SNAPPY),
            down: Many::new(SNAPPY),
            seen: Many::new(FADE),
            known: HashMap::new(),
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
        }
    }

    fn all(&self, cx: &Context<Self>) -> Vec<String> {
        self.model.read(cx).recently_deleted().iter().map(|one| one.id().to_owned()).collect()
    }

    fn ask(&mut self, asks: Option<Asks>, cx: &mut Context<Self>) {
        self.asking.to(f32::from(matches!(asks, Some(Asks::All(_)))));
        self.asks = asks;
        cx.notify();
    }

    /// What was asked about is no longer what is here.
    fn ask_no_more(&mut self, cx: &mut Context<Self>) {
        let is_over = match &self.asks {
            None => false,
            Some(Asks::One(id)) => !self.all(cx).contains(id),
            Some(Asks::All(ids)) => self.all(cx) != *ids,
        };
        if is_over {
            self.ask(None, cx);
        }
    }

    fn put_back(&mut self, ids: &[String], cx: &mut Context<Self>) {
        self.ask(None, cx);
        self.model.update(cx, |model, cx| model.put_back_deleted(ids, cx));
    }

    /// Yes to the question about this one, or about all. A button on its way out has nothing to say any more.
    fn delete(&mut self, one: Option<&str>, cx: &mut Context<Self>) {
        let ids = match (&self.asks, one) {
            (Some(Asks::One(id)), Some(one)) if id == one => vec![id.clone()],
            (Some(Asks::All(ids)), None) => ids.clone(),
            _ => return,
        };
        self.ask(None, cx);
        self.model.update(cx, |model, cx| _ = model.delete_for_good(&ids, cx));
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key != "escape" {
            return;
        }
        cx.stop_propagation();
        if self.asks.is_some() { self.ask(None, cx) } else { cx.emit(Close) }
    }

    /// Where everything is in this frame. `columns` beside each other.
    fn arrange(&mut self, gone: Vec<Gone>, columns: usize) {
        let now = freshcoat_kit::now();
        let ids: Vec<String> = gone.iter().map(|one| one.id().to_owned()).collect();
        let is_first = self.known.is_empty();
        for (i, one) in gone.into_iter().enumerate() {
            let id = one.id().to_owned();
            self.across.to(id.clone(), (i % columns) as f32);
            self.down.to(id.clone(), (i / columns) as f32);
            self.seen.enter(id.clone(), f32::from(is_first), 1.0);
            let days = one.days_left(now);
            self.known.insert(id, (one, days));
        }
        self.seen.leave_others(&ids, 0.0);
    }

    fn head(&mut self, count: usize, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let asks = self.asking.now(window);
        let is_asking = matches!(self.asks, Some(Asks::All(_)));
        let words = if is_asking {
            if count == 1 { "It will be gone for good.".to_owned() } else { format!("All {count} will be gone for good.") }
        } else {
            "What you delete waits here for 30 days, with its photo or video.".to_owned()
        };
        let usual = div()
            .flex()
            .gap(px(space::XS))
            .opacity(1.0 - asks)
            .child(button("back-all", "Put everything back").small().icon(Icon::Undo).on_click(cx.listener(|own, _, _, cx| {
                let all = own.all(cx);
                own.put_back(&all, cx);
            })))
            .child(
                button("delete-all", "Delete everything…")
                    .small()
                    .icon(Icon::Trash)
                    .on_click(cx.listener(|own, _, _, cx| own.ask(Some(Asks::All(own.all(cx))), cx))),
            );
        let sure = div()
            .flex()
            .gap(px(space::XS))
            .opacity(asks)
            .child(button("keep-all", "Keep them").small().key("esc").on_click(cx.listener(|own, _, _, cx| own.ask(None, cx))))
            .child(button("delete-all-now", "Delete for good").small().main().on_click(cx.listener(|own, _, _, cx| own.delete(None, cx))));
        div()
            .flex()
            .items_center()
            .gap(px(space::M))
            .child(button("deleted-back", "Settings").small().icon(Icon::ChevronLeft).on_click(cx.listener(|_, _, _, cx| cx.emit(Close))))
            .child(sans(text::BODY).flex_1().min_w_0().text_color(fg().opacity(0.78)).child(swap("deleted-words", words)))
            .when(count > 0, |el| el.child(div().flex_none().child(if asks > 0.5 { sure } else { usual })))
    }

    fn tile(&self, id: &str, wide: f32, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (gone, days) = self.known.get(id)?;
        let is_asked = self.asks == Some(Asks::One(id.to_owned()));
        let name = |part: &str| SharedString::from(format!("{part}-{id}"));
        let (own, now) = touch(name("gone"), is_asked, false, window, cx);
        let look = self.model.read(cx).look_of(gone).cloned();
        let high = wide / 1.6;
        let (back, asks, sure) = (id.to_owned(), id.to_owned(), id.to_owned());
        let offers = div()
            .absolute()
            .inset_0()
            .p(px(space::XS))
            .flex()
            .items_end()
            .justify_between()
            .opacity(now.hover * (1.0 - now.on))
            .child(
                button(name("back"), "Put back")
                    .small()
                    .main()
                    .on_click(cx.listener(move |own, _, _, cx| own.put_back(std::slice::from_ref(&back), cx))),
            )
            .child(
                button(name("delete"), "Delete for good…")
                    .small()
                    .icon(Icon::Trash)
                    .icon_only()
                    .on_click(cx.listener(move |own, _, _, cx| own.ask(Some(Asks::One(asks.clone())), cx))),
            );
        let question = div()
            .absolute()
            .inset_0()
            .rounded(px(look::TILE_RADIUS))
            .bg(ground().opacity(0.8))
            .opacity(now.on)
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(space::S))
            .child(sans(text::BODY).font_weight(FontWeight::MEDIUM).child("Gone for good?"))
            .child(
                div()
                    .flex()
                    .gap(px(space::XS))
                    .child(button(name("keep"), "Keep it").small().on_click(cx.listener(|own, _, _, cx| own.ask(None, cx))))
                    .child(
                        button(name("sure"), "Delete")
                            .small()
                            .main()
                            .on_click(cx.listener(move |own, _, _, cx| own.delete(Some(&sure), cx))),
                    ),
            );
        let face = div()
            .relative()
            .w_full()
            .h(px(high))
            .child(picture(name("look"), &self.model, look, Detail::Medium).radius(look::TILE_RADIUS))
            .child(picture_edge(look::TILE_RADIUS, 0.0))
            .when(now.on < 0.5, |el| el.child(offers))
            .when(now.on > 0.0, |el| el.child(question));
        let about = match gone {
            Gone::Picture(_) => left(*days),
            Gone::Collection(own) => {
                let n = own.pictures.iter().filter(|id| !self.model.read(cx).is_gone_for_good(id)).count();
                format!("Collection, {n} picture{}, {}", if n == 1 { "" } else { "s" }, left(*days).to_lowercase())
            }
        };
        let words = div()
            .pt(px(space::XS))
            .child(sans(text::BODY).truncate().child(gone.name().to_owned()))
            .child(sans(text::META).truncate().text_color(fg().opacity(0.62)).child(about));
        Some(wire_silent(div().id(name("gone")), &own, false).w(px(wide)).child(face).child(words).into_any_element())
    }
}

impl Render for Deleted {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let gone = self.model.read(cx).recently_deleted();
        let count = gone.len();
        let room = f32::from(window.viewport_size().width) - 2.0 * space::PAGE - 2.0 * PAD;
        let columns = (((room + GAP) / (TILE + GAP)).floor() as usize).max(1);
        let wide = (room - GAP * (columns - 1) as f32) / columns as f32;
        let step = wide / 1.6 + CAPTION + GAP;
        self.arrange(gone, columns);
        let top = -f32::from(self.scroll.offset().y);
        let view = f32::from(window.viewport_size().height);
        let mut ids: Vec<String> = self.known.keys().cloned().collect();
        ids.sort_unstable();
        let mut tiles = Vec::new();
        for id in ids {
            let (x, y) = (self.across.now(&id, window).unwrap_or(0.0), self.down.now(&id, window).unwrap_or(0.0));
            let Some(seen) = self.seen.now(&id, window) else {
                self.known.remove(&id);
                self.across.remove(&id);
                self.down.remove(&id);
                continue;
            };
            let at = y * step;
            if at + step < top - view || at > top + 2.0 * view {
                continue;
            }
            if let Some(tile) = self.tile(&id, wide, window, cx) {
                tiles.push(div().absolute().left(px(x * (wide + GAP))).top(px(at)).opacity(seen).child(tile));
            }
        }
        let rows = count.div_ceil(columns) as f32;
        let empty = div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .child(sans(text::BODY).text_color(fg().opacity(0.62)).child("Nothing is waiting here."));
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .flex()
            .flex_col()
            .gap(px(space::M))
            .child(self.head(count, window, cx))
            .child(
                panel().strong().flex_1().min_h_0().relative().when(self.known.is_empty(), |el| el.child(empty)).child(
                    div()
                        .id("deleted")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .p(px(PAD))
                        .child(div().relative().w(px(room)).h(px((rows * step - GAP).max(0.0))).children(tiles)),
                ),
            )
    }
}

#[cfg(test)]
mod tests {
    use freshcoat_model::fixtures::Fixture;
    use gpui::{AppContext, TestAppContext};

    use super::*;

    #[gpui::test]
    fn only_what_was_asked_about_goes(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let fixture = Fixture { has_mac_wallpapers: false, ..Fixture::default() };
        let (model, page) = cx.update(|cx| {
            freshcoat_ui::init(cx);
            freshcoat_model::init(cx);
            let model = fixture.model(cx);
            (model.clone(), cx.new(|cx| Deleted::new(model, cx)))
        });
        let ids = model.read_with(cx, |model, _| model.newest().iter().take(3).map(|own| own.id.clone()).collect::<Vec<_>>());
        let delete = |id: &String, cx: &mut TestAppContext| {
            model.update(cx, |model, cx| model.delete_picture(&model.picture(id).unwrap().clone(), cx));
        };
        let left = |cx: &mut TestAppContext| model.read_with(cx, |model, _| model.recently_deleted().len());
        let ask_about_all = |cx: &mut TestAppContext| page.update(cx, |own, cx| own.ask(Some(Asks::All(own.all(cx))), cx));
        delete(&ids[0], cx);
        delete(&ids[1], cx);

        ask_about_all(cx);
        delete(&ids[2], cx);
        assert!(page.read_with(cx, |own, _| own.asks.is_none()), "nobody has seen the third one");
        page.update(cx, |own, cx| own.delete(None, cx));
        assert_eq!(left(cx), 3);

        page.update(cx, |own, cx| own.ask(Some(Asks::One(ids[0].clone())), cx));
        page.update(cx, |own, cx| own.delete(Some(&ids[1]), cx));
        assert_eq!(left(cx), 3, "the button of another one");
        page.update(cx, |own, cx| own.delete(Some(&ids[0]), cx));
        assert_eq!(left(cx), 2);

        ask_about_all(cx);
        model.update(cx, |model, cx| model.put_back_deleted(&ids, cx));
        delete(&ids[1], cx);
        assert!(page.read_with(cx, |own, _| own.asks.is_none()), "that was about others");
        ask_about_all(cx);
        page.update(cx, |own, cx| own.delete(None, cx));
        assert_eq!(left(cx), 0);
        assert!(model.read_with(cx, |model, _| model.picture(&ids[2]).is_some()));
    }

    #[test]
    fn the_days_read_well() {
        assert_eq!([left(30), left(2), left(1)], ["30 days left", "2 days left", "Last day"]);
        assert_eq!(note(&[], freshcoat_kit::now()), "What you delete waits here for 30 days");
    }
}

//! One picture over the whole window, with everything you can do with it. It grows out of its tile and goes back into it.

use freshcoat_kit::{Picture, PictureSlot, Rect, Showing, Size};
use freshcoat_model::{Detail, Lack, WallpaperDrag, members, picture};
use freshcoat_ui::{FADE, Follow, HOVER, Icon, SNAPPY, context_menu, fg, ground, icon, look, motion::lerp, poster, sans, text_field, tip};
use gpui::{
    AnyElement, Context, CursorStyle, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    Window, div, prelude::FluentBuilder, px,
};

use crate::{
    hand::Lifts,
    look_row::Stand,
    missing::{MISSING, last_seen},
    moving::Swap,
    naming::Whose,
    parts::{fall, pt, shade},
    plays::{Plays, Said},
    text::Words,
    wall::Wall,
};

/// What it says under the name.
#[derive(Clone, PartialEq)]
struct Facts {
    homes: String,
    is_dark: Option<bool>,
    is_missing: bool,
    /// Its shape or an effect isn't here.
    is_lacking: bool,
}

pub struct LookView {
    picture: Picture,
    /// 0 is its tile, 1 the whole window.
    grow: Follow,
    /// The fade of everything but the picture.
    words: Follow,
    /// How much of it there is, when it goes without going back into its tile.
    shown: Follow,
    opened: usize,
    title: Swap<(String, String)>,
    over_title: Follow,
    facts: Swap<Facts>,
    set: Swap<Stand>,
    /// The last small picture there is of it lies in its place.
    missing: Follow,
    plays: Plays,
}

impl LookView {
    /// Whether nothing of the page can be seen.
    pub fn covers(&self) -> bool {
        self.grow.target() == 1.0 && !self.grow.is_moving() && self.shown.at() == 1.0
    }
}

pub fn title_size(window: Size) -> f64 {
    (window.width * 0.0535).clamp(46.0, 104.0)
}

/// From the window's edge to the words.
fn side(window: Size) -> f64 {
    (window.width / 30.0).max(if window.width < 1040.0 { 32.0 } else { 48.0 }).round()
}

/// Room for everything in one line.
fn is_wide(window: Size) -> bool {
    window.width >= 1000.0
}

/// Over the name and what stands on it.
pub fn notice_inset(window: Size) -> f32 {
    let name = title_size(window) as f32 * freshcoat_ui::poster::HEIGHT;
    name + if is_wide(window) { 148.0 } else { 204.0 }
}

/// How dense the ground is that the words stand on. Many pictures have words of their own down here.
const SOLID: f32 = 0.96;

impl Wall {
    fn facts(&self, picture: &Picture, cx: &Context<Self>) -> Facts {
        let model = self.model.read(cx);
        let homes = model.collections().iter().filter(|collection| members(collection).any(|id| *id == picture.id));
        let homes: Vec<String> = homes.map(|collection| collection.name.clone()).collect();
        if model.is_missing(&picture.recipe) {
            return Facts { homes: MISSING.into(), is_dark: None, is_missing: true, is_lacking: false };
        }
        let is_dark = model.slot_is_dark(&PictureSlot::new(picture.id.clone()));
        let lack = model.lack(&picture.recipe);
        let homes = lack.map_or_else(|| Words::homes(&homes), Lack::line);
        Facts { homes, is_dark, is_missing: false, is_lacking: lack.is_some() }
    }

    fn stand(&self, picture: &Picture, cx: &Context<Self>) -> Stand {
        let model = self.model.read(cx);
        match model.is_showing(&Showing::Picture(picture.id.clone())) {
            _ if model.is_missing(&picture.recipe) => Stand::Missing,
            true => Stand::On,
            false => Stand::Off,
        }
    }

    /// The large picture, to go over everything else on the page.
    pub fn large(&mut self, window_size: Size, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.let_go(window, cx);
        let now = self.memory.look().and_then(|id| self.model.read(cx).picture(id)).cloned();
        let is_there = now.is_some();
        if let Some(picture) = now {
            let facts = self.facts(&picture, cx);
            let stand = self.stand(&picture, cx);
            let name = (picture.id.clone(), picture.name.clone());
            let opened = self.memory.opened();
            let view = self.look.get_or_insert_with(|| LookView {
                picture: picture.clone(),
                grow: Follow::new(0.0, SNAPPY),
                words: Follow::new(0.0, FADE),
                shown: Follow::new(1.0, FADE),
                opened: 0,
                title: Swap::new(name.clone()),
                over_title: Follow::new(0.0, HOVER),
                facts: Swap::new(facts.clone()),
                set: Swap::new(stand),
                missing: Follow::new(f32::from(stand == Stand::Missing), FADE),
                plays: Plays::default(),
            });
            view.picture = picture;
            view.missing.to(f32::from(stand == Stand::Missing));
            view.shown.snap(1.0);
            if view.opened != opened {
                view.opened = opened;
                self.memory.is_look_open = true;
            }
        }
        let is_open = self.memory.is_look_open;
        let view = self.look.as_mut()?;
        if is_there {
            view.grow.to(f32::from(is_open));
            view.words.to(f32::from(is_open));
        } else {
            view.shown.to(0.0);
        }
        let (grow, words, shown) = (view.grow.now(window), view.words.now(window), view.shown.now(window));
        let is_back = is_there && !is_open && grow <= 0.004;
        if is_back || shown == 0.0 {
            self.look = None;
            if is_back {
                self.memory.closed();
            }
            return None;
        }

        let picture_now = view.picture.clone();
        let is_growing = view.grow.is_moving();
        // A picture that isn't among the tiles comes from the middle.
        let away = Rect::new(window_size.width * 0.2, window_size.height * 0.2, window_size.width * 0.6, window_size.height * 0.6);
        let (tile, corner) = self.home_of_look(&picture_now.id).unwrap_or((away, look::TILE_RADIUS));
        let between = |from: f64, to: f64| from + (to - from) * f64::from(grow);
        let (width, height) = (between(tile.width, window_size.width).max(1.0), between(tile.height, window_size.height).max(1.0));
        let radius = lerp(corner, 0.0, grow).max(0.0);
        let recipe = || picture_now.recipe.clone();
        let view = self.look.as_mut()?;
        let missing = view.missing.now(window);
        let film = view.plays.follow(&picture_now, (is_open, is_growing), (window_size, radius), &self.model, window, cx);
        let frame = div()
            .absolute()
            .left(pt(between(tile.x, 0.0)))
            .top(pt(between(tile.y, 0.0)))
            .w(pt(width))
            .h(pt(height))
            .when(missing < 1.0, |el| el.child(picture("picture", &self.model, recipe(), Detail::Window).once().now().radius(radius)))
            .when(missing > 0.0, |el| {
                let last = last_seen("last", &self.model, recipe()).radius(radius);
                el.child(div().absolute().inset_0().opacity(missing).child(last))
            })
            .children(film.map(|(live, much)| div().absolute().inset_0().opacity(much).child(live)));
        // The drawing for the whole window begins with the click, not when the picture has arrived.
        let ahead = (is_growing && missing == 0.0).then(|| {
            let whole = div().absolute().inset_0().opacity(0.0);
            whole.child(picture("ahead", &self.model, recipe(), Detail::Window).once().now())
        });
        let text = (words > 0.0).then(|| self.look_words(window_size, &picture_now, window, cx));
        let desk = self.desk(cx);
        let id = picture_now.id.clone();
        // Above the words: a hand that presses a button moves a little too.
        let grip = (is_open && is_there).then(|| {
            let lifts = Lifts::new(&id, &picture_now.recipe, cx.weak_entity()).alone();
            let leaves = lifts.clone();
            let grip = div().id("grip").absolute().top_0().left_0().right_0().bottom(px(notice_inset(window_size)));
            let grip = grip.on_drag(lifts.drag(), move |_, grip, _, cx| lifts.begin(grip, cx));
            grip.external_drag_payload(move |_: &WallpaperDrag, _, _| leaves.payload())
        });
        let sheet = div()
            .relative()
            .w(pt(window_size.width))
            .h(pt(window_size.height))
            .child(div().absolute().inset_0().bg(ground().opacity(grow.clamp(0.0, 1.0))))
            .children(ahead)
            .child(frame)
            .children(grip)
            .children(text.map(|text| div().absolute().inset_0().opacity(words).child(shade(150.0, 0.6, true)).child(text)));
        Some(
            div()
                .id("large")
                .absolute()
                .inset_0()
                // Also on its way back: the second click of a double-click on Back would open what is under it.
                .occlude()
                .opacity(shown)
                .child(context_menu("look menu", sheet).items(move |_, cx| if is_open { desk.look(&id, cx) } else { Vec::new() }))
                .children(self.flight(window, cx).map(|flight| {
                    // It counts from the wall's corner.
                    let (x, y) = self.sight.at;
                    div().absolute().left(pt(x)).top(pt(y)).child(flight)
                }))
                .into_any_element(),
        )
    }

    fn look_words(&mut self, room: Size, now: &Picture, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let facts = self.facts(now, cx);
        let (stand, said) = (self.stand(now, cx), Said::of(now, self.model.read(cx)));
        let field = self.field_of(&Whose::Look(now.id.clone()));
        let Some(view) = &mut self.look else { return div().into_any_element() };
        let titles = view.title.follow(&(now.id.clone(), now.name.clone()), window);
        let facts = view.facts.follow(&facts, window);
        let sets = view.set.follow(&stand, window);
        let over_title = view.over_title.now(window);
        let naming = field.as_ref().map_or(0.0, |(_, shown)| *shown);

        let (size, content) = (title_size(room), room.width - side(room) * 2.0);
        let high = size * f64::from(poster::HEIGHT);
        let last = titles.len().saturating_sub(1);
        let titles = titles.into_iter().enumerate().map(|(index, ((_, name), shown))| {
            let much = shown * (1.0 - naming) * (1.0 - 0.18 * over_title);
            let line =
                div().absolute().left_0().bottom_0().opacity(much).child(poster(name, size as f32, poster::WIDE).fit(content as f32));
            if index != last || naming > 0.0 {
                return line.into_any_element();
            }
            line.id("title")
                .cursor(CursorStyle::IBeam)
                .on_hover(cx.listener(|own, on: &bool, _, cx| {
                    if let Some(view) = &mut own.look {
                        view.over_title.to(f32::from(*on));
                        cx.notify();
                    }
                }))
                .tooltip(|_, cx| tip("Rename").view(cx))
                .on_click(cx.listener(|own, _, _, cx| own.rename_look(cx)))
                .into_any_element()
        });
        let field = field.map(|(field, shown)| {
            let box_ = div().absolute().left_0().bottom_0().w(pt(content.min(900.0))).opacity(shown);
            box_.child(text_field(&field)).child(div().absolute().left_0().right_0().bottom(px(-6.0)).h(px(2.0)).bg(fg().opacity(0.6)))
        });
        let title = div().relative().w_full().h(pt(high.max(size * 0.9 * 0.775))).children(titles).children(field);

        let (film, taken) = view.plays.line(said, content, window, cx).unzip();
        let taken = taken.unwrap_or(0.0);
        let facts = facts.into_iter().map(|(facts, shown)| {
            let sign = if facts.is_missing { Icon::CloudSlash } else { Icon::Info };
            let gone =
                (facts.is_missing || facts.is_lacking).then(|| icon(sign, 17.0).flex_none().mr(px(-9.0)).text_color(fg().opacity(0.88)));
            let tone = facts.is_dark.map(|dark| {
                let (symbol, words) = if dark { (Icon::Moon, "counts as dark") } else { (Icon::Sun, "counts as bright") };
                div().flex().flex_none().items_center().gap(px(7.0)).child(icon(symbol, 16.0).text_color(fg().opacity(0.88))).child(words)
            });
            let homes = div().min_w_0().truncate().child(facts.homes);
            let row = div().absolute().inset_0().pr(pt(taken)).flex().items_center().gap(px(18.0)).opacity(shown);
            row.children(gone).child(homes).children(tone)
        });
        let facts = sans(16.0)
            .relative()
            .mt(px(14.0))
            .mb(px(22.0))
            .h(px(21.0))
            .w_full()
            .whitespace_nowrap()
            .font_weight(FontWeight::MEDIUM)
            .text_color(fg().opacity(0.88))
            .children(facts)
            .children(film);

        let (left, right) = (self.look_actions(room, now, sets, cx), self.look_around(now, cx));
        let row = if is_wide(room) {
            div().flex().items_center().justify_between().gap(px(16.0)).child(left).child(right)
        } else {
            div().flex().flex_col().items_start().gap(px(10.0)).child(left).child(right)
        };
        let fade = (room.height * 0.26).clamp(120.0, 300.0);
        let fade = (fade / 12.0).round() * 12.0;
        let eased = (0..=12).map(|step| {
            let x = step as f32 / 12.0;
            (x, (1.0 - x * x * (3.0 - 2.0 * x)) * SOLID)
        });
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .child(div().absolute().left_0().right_0().top_0().h(pt(fade)).child(fall(eased, fade, false).bottom_0()))
            .child(div().absolute().left_0().right_0().top(pt(fade)).bottom_0().bg(ground().opacity(SOLID)))
            .child(
                div().relative().flex().flex_col().px(pt(side(room))).pt(pt(fade + 14.0)).pb(px(32.0)).child(title).child(facts).child(row),
            )
            .into_any_element()
    }
}

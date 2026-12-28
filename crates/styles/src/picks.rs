//! What a click on a strip does, and which pictures come next.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use freshcoat_kit::{Style, styles::Hue};
use gpui::{Bounds, Context, Pixels};

use crate::{
    fly::{Flight, To},
    page::StylesPage,
    roll::At,
    sizes::Sizes,
};

/// How long the last round is looked at before the next one is made.
const LATER: Duration = Duration::from_millis(700);
/// How long the pointer rests on a strip before its first pictures are drawn.
const WARM: Duration = Duration::from_millis(90);
/// While the slider moves the pictures follow this often.
const LIVE: Duration = Duration::from_millis(70);

impl StylesPage {
    /// `with`: together with the one that is picked.
    pub(crate) fn pick(&mut self, key: u64, with: bool, cx: &mut Context<Self>) {
        let was_open = self.is_open();
        if self.strips.picked == [key] || self.strips.get(key).is_none() {
            return;
        }
        self.strips.picked = match self.strips.picked.first() {
            Some(first) if with && *first != key => vec![*first, key],
            _ => vec![key],
        };
        if !self.is_mix() {
            self.desk.is_open = false;
        }
        if was_open {
            self.name_leaves_title(key);
            self.navigator.update(cx, |navigator, cx| navigator.go_inside("Styles", cx));
        }
        self.pick_done(cx);
    }

    pub(crate) fn pick_done(&mut self, cx: &mut Context<Self>) {
        self.strips.over = None;
        self.over.own = None;
        self.stage.to(1.0);
        self.renew_style();
        self.more(cx);
    }

    fn renew_style(&mut self) {
        let picked: Vec<&Arc<Style>> = self.strips.picked.iter().filter_map(|key| Some(&self.strips.get(*key)?.style)).collect();
        self.style = match picked[..] {
            [one] => Some(one.clone()),
            [one, other] => Some(Arc::new(Style::both(one, other))),
            _ => None,
        };
    }

    pub(crate) fn is_mix(&self) -> bool {
        let of = |key: &u64| self.strips.get(*key).is_some_and(|strip| strip.style.id == "mix");
        self.strips.picked.len() == 1 && self.strips.picked.iter().any(of)
    }

    /// One of somebody's own from under the strips, or the strip it has already.
    pub(crate) fn pick_own(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(own) = self.yours.get(at).filter(|_| self.is_open()).cloned() else { return };
        let known = self.strips.of(&own.id());
        let key = known.or_else(|| {
            let style = own.style(self.model.read(cx))?;
            Some(self.strips.insert(0, style, own.faces[0].clone(), self.sizes.width))
        });
        if let Some(key) = key {
            self.pick(key, false, cx);
        }
    }

    /// "More like this": the picture becomes a style, and its strip opens beside the one that is picked.
    pub(crate) fn like(&mut self, at: At, from: Option<Bounds<Pixels>>, cx: &mut Context<Self>) {
        let Some(tile) = self.roll.tile(at) else { return };
        let (id, recipe) = (format!("like {}", tile.id), tile.recipe.clone());
        let id = format!("{id} {}", recipe.stamp());
        let Some(style) = Style::like(id.clone(), &tile.name, std::slice::from_ref(&recipe)) else { return };
        let key = self.strips.of(&id).unwrap_or_else(|| {
            let beside = self.strips.picked.last().and_then(|key| self.strips.place(*key)).map_or(0, |at| at + 1);
            let key = self.strips.insert(beside, Arc::new(style), recipe.clone(), self.sizes.width);
            if let Some(from) = from {
                self.flights.push(Flight::new(recipe, from, To::Strip(key), 0));
            }
            key
        });
        self.pick(key, false, cx);
    }

    /// The own mix opens. It begins with what the picked style is made of.
    pub(crate) fn open_desk(&mut self, cx: &mut Context<Self>) {
        if let Some(style) = self.style.clone().filter(|style| style.id != "mix") {
            self.desk.begin_with(&style);
        }
        self.desk.is_open = true;
        let Some((style, cover)) = self.desk.style() else { return };
        match self.strips.of("mix") {
            Some(key) => {
                let place = self.strips.place(key).expect("it has one");
                (self.strips.all[place].style, self.strips.all[place].cover) = (style, cover);
                if self.strips.picked == [key] { self.renew_mix(cx) } else { self.pick(key, false, cx) }
            }
            None => {
                let key = self.strips.insert(self.strips.all.len(), style, cover, self.sizes.width);
                self.pick(key, false, cx);
            }
        }
        cx.notify();
    }

    pub(crate) fn close_desk(&mut self, cx: &mut Context<Self>) {
        self.desk.is_open = false;
        cx.notify();
    }

    /// Something was switched on or off in it.
    pub(crate) fn renew_mix(&mut self, cx: &mut Context<Self>) {
        let (Some(key), Some((style, _))) = (self.strips.of("mix"), self.desk.style()) else { return };
        let place = self.strips.place(key).expect("it has one");
        self.strips.all[place].style = style;
        self.renew_style();
        self.again(false, cx);
    }

    // The wall --------------------------------------------------------------------------------------------------------

    pub(crate) fn more(&mut self, cx: &mut Context<Self>) {
        let Some(style) = self.style.clone() else { return };
        let taken = self.taken_names(cx);
        self.roll.more(&style, &self.wish, &self.sizes, &taken);
        self.prepare_later(cx);
        cx.notify();
    }

    fn prepare_later(&mut self, cx: &mut Context<Self>) {
        self.next_round = Some(cx.spawn(async move |own, cx| {
            cx.background_executor().timer(LATER).await;
            own.update(cx, |own, cx| {
                let (Some(style), taken) = (own.style.clone(), own.taken_names(cx)) else { return };
                own.roll.prepare(&style, &own.wish, own.sizes.count(), &taken);
                cx.notify();
            })
            .ok();
        }));
    }

    /// The pointer rests on a strip: its first pictures are drawn before the click.
    pub(crate) fn warm_up(&mut self, cx: &mut Context<Self>) {
        let over = self.strips.over.filter(|_| self.is_open()).map(|at| self.strips.all[at].key);
        let Some(key) = over else { return self.warm = None };
        if self.warm.as_ref().is_some_and(|(warm, _)| *warm == key) {
            return;
        }
        let wait = cx.spawn(async move |own, cx| {
            cx.background_executor().timer(WARM).await;
            own.update(cx, |own, cx| {
                let Some(style) = own.strips.get(key).map(|strip| strip.style.clone()).filter(|_| own.is_open()) else { return };
                let taken = own.taken_names(cx);
                own.roll.prepare(&style, &own.wish, own.sizes.count(), &taken);
                cx.notify();
            })
            .ok();
        });
        self.warm = Some((key, wait));
    }

    /// The last round once more, for another colour, a calmer or wilder one, or another mix.
    pub(crate) fn again(&mut self, is_live: bool, cx: &mut Context<Self>) {
        let Some(style) = self.style.clone() else { return };
        self.is_live = is_live;
        (self.lived, self.catch_up) = (Some(Instant::now()), None);
        let taken = self.taken_names(cx);
        let keeping = &self.keeping;
        self.roll.again(&style, &self.wish, |tile| keeping.taken(tile.id, &tile.recipe).is_some(), &taken);
        if is_live {
            self.next_round = None
        } else {
            self.prepare_later(cx)
        }
        cx.notify();
    }

    pub(crate) fn set_hue(&mut self, hue: Option<Hue>, cx: &mut Context<Self>) {
        self.wish.hue = hue;
        self.again(false, cx);
    }

    /// The pictures follow the slider as fast as they can be drawn, and no faster: a wish that is taken back is never seen.
    pub(crate) fn set_wild(&mut self, wild: f32, is_done: bool, cx: &mut Context<Self>) {
        self.wish.wild = wild;
        let since = self.lived.map_or(LIVE, |lived| lived.elapsed());
        if is_done || since >= LIVE {
            return self.again(!is_done, cx);
        }
        if self.catch_up.is_none() {
            self.catch_up = Some(cx.spawn(async move |own, cx| {
                cx.background_executor().timer(LIVE.saturating_sub(since)).await;
                own.update(cx, |own, cx| own.again(true, cx)).ok();
            }));
        }
        cx.notify();
    }

    /// The window has another size.
    pub(crate) fn fit(&mut self, sizes: Sizes, cx: &mut Context<Self>) {
        let is_other = sizes.count() != self.sizes.count();
        self.sizes = sizes;
        self.flights.clear();
        self.is_resized = true;
        if is_other {
            let taken = self.taken_names(cx);
            let keeping = &self.keeping;
            self.roll.fit(sizes.count(), |tile| keeping.taken(tile.id, &tile.recipe).is_some(), &taken);
            if self.style.is_some() {
                self.prepare_later(cx);
            }
        }
    }
}

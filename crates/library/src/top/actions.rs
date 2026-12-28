//! What can be done with the one on top: the one thing first, everything else behind the three dots.

use freshcoat_kit::{PictureSlot, Rect};
use freshcoat_model::{PhotoInHand, Route, WallpaperModel};
use freshcoat_ui::{Icon, Item, button, item, line_item, menu};
use freshcoat_wall::{
    CHOOSE_AGAIN, Face, PUT_ON, choose_again,
    parts::{pt, text_width},
};
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, Window, div};

use crate::{
    layout::Layout,
    page::LibraryPage,
    shown::{Shown, What},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Act {
    PutOn,
    /// The other displays, while each has its own.
    Which,
    /// What was on goes on, after Freshcoat left the desktop alone.
    Again,
    /// The first collection, while nothing is on.
    PutFirst,
    /// There is nothing to put on at all.
    Shuffle,
    /// Its photo is gone from this Mac.
    ChooseAgain,
    Skip,
    /// To what was on before.
    Back,
    Studio,
    /// Its shape waits for a yes.
    Use,
    Open,
    Add,
    Delete,
    More,
}

impl Act {
    /// Beside the one before it, also where the others stand under each other.
    fn is_beside(self) -> bool {
        matches!(self, Self::Which | Self::More)
    }

    fn symbol(self) -> Option<Icon> {
        match self {
            Self::PutOn | Self::PutFirst | Self::Again | Self::ChooseAgain => None,
            Self::Which => Some(Icon::ChevronDown),
            Self::Shuffle => Some(Icon::Shuffle),
            Self::Skip => Some(Icon::ForwardEnd),
            Self::Back => Some(Icon::Undo),
            Self::Delete => Some(Icon::Trash),
            Self::Studio => Some(Icon::Sliders),
            Self::Use => Some(Icon::Checkmark),
            Self::Open => Some(Icon::ArrowRight),
            Self::Add => Some(Icon::Plus),
            Self::More => Some(Icon::Ellipsis),
        }
    }
}

/// `is_each`: every display has its own. `can_skip`: something comes after what is on.
pub(crate) fn acts(shown: &Shown, is_each: bool, can_skip: bool) -> Vec<Act> {
    use Act::*;
    let has_picture = shown.slot.is_some();
    let is_collection = shown.collection().is_some();
    let waits = shown.waits.is_some();
    let (again, back, first) = (shown.again.is_some(), shown.back.is_some(), shown.first.is_some());
    let list = match shown.what {
        What::Nothing => vec![(Again, again), (PutFirst, !again && first), (Shuffle, !again && !first)],
        What::Left => {
            vec![(Again, again), (Back, !again && back), (PutFirst, !again && !back && first), (Shuffle, !again && !back && !first)]
        }
        // What needs the photo isn't there.
        What::On if shown.is_missing => vec![(ChooseAgain, true), (Skip, can_skip), (Delete, true), (More, true)],
        What::Picked if shown.is_missing => {
            vec![(ChooseAgain, true), (Open, is_collection), (Delete, !is_collection), (More, true)]
        }
        What::On => vec![(Skip, can_skip), (Back, back), (Use, waits), (Studio, has_picture && !waits), (Open, !has_picture), (More, true)],
        What::Picked => vec![
            (PutOn, has_picture),
            (Which, has_picture && is_each),
            (Use, waits),
            (Studio, has_picture && !is_collection && !waits),
            (Open, is_collection),
            (Add, !is_collection),
            (More, true),
        ],
    };
    list.into_iter().filter(|(_, is_there)| *is_there).map(|(act, _)| act).collect()
}

/// One button as it is drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    pub label: SharedString,
    pub is_small: bool,
    /// The one thing to do here.
    pub is_main: bool,
}

/// Where buttons are.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Style {
    /// On the page itself.
    Tall,
    /// In the thin bar.
    Bar,
}

impl Style {
    fn height(self) -> f64 {
        if self == Self::Tall { 46.0 } else { 38.0 }
    }

    /// As wide as `button` gets.
    fn width(self, act: Act, spec: &Spec, window: &Window) -> f64 {
        if spec.is_small {
            return self.height();
        }
        let (size, pad) = if self == Self::Tall { (16.0, 19.0) } else { (14.0, 16.0) };
        let symbol = if act.symbol().is_some() { 23.0 } else { 0.0 };
        (text_width(&spec.label, size, FontWeight::MEDIUM, window) + pad * 2.0 + symbol + 2.0).ceil()
    }
}

/// What gives way where there isn't room for all of them: the menu has it too.
fn fitted(acts: Vec<(Act, Spec, f64)>, room: f64, small: f64) -> Vec<(Act, Spec, f64)> {
    let wide = |acts: &[(Act, Spec, f64)]| acts.iter().map(|(_, _, width)| width + Layout::GAP).sum::<f64>() - Layout::GAP;
    let mut acts = acts;
    for goes in [Act::Back, Act::Add] {
        if wide(&acts) > room {
            acts.retain(|(act, spec, _)| *act != goes || spec.is_main);
        }
    }
    for gives in [Act::Skip, Act::Studio, Act::Use, Act::Open, Act::Delete] {
        if wide(&acts) > room
            && let Some(one) = acts.iter_mut().find(|(act, ..)| *act == gives)
        {
            (one.1.is_small, one.2) = (true, small);
        }
    }
    acts
}

impl LibraryPage {
    pub(crate) fn acts(&self, style: Style, room: Option<f64>, window: &Window, cx: &Context<Self>) -> Vec<(Act, Spec, f64)> {
        let model = self.model.read(cx);
        let can_skip = self.shown.what == What::On && model.skipped(self.shown.display.as_deref()).is_some();
        let list = acts(&self.shown, self.shown.display.is_some(), can_skip).into_iter().map(|act| {
            let label = match act {
                Act::PutOn => PUT_ON.into(),
                Act::PutFirst => self.shown.first.as_ref().map_or("".into(), |(_, name)| format!("Put on {}", short(name)).into()),
                Act::Again => format!("Go on with {}", short(self.shown.again.as_deref().unwrap_or_default())).into(),
                Act::Back => format!("Back to {}", self.shown.back.as_ref().map_or(String::new(), |(_, name)| short(name))).into(),
                Act::ChooseAgain => CHOOSE_AGAIN.into(),
                Act::Delete => "Delete".into(),
                Act::Shuffle => "Shuffle something".into(),
                Act::Skip => "Skip to the next".into(),
                Act::Studio => "Change it in the Studio".into(),
                Act::Use => self.shown.waits.clone().unwrap_or_default().into(),
                Act::Open => "Open".into(),
                Act::Add => "Add to a collection".into(),
                Act::Which => "On another display".into(),
                Act::More => SharedString::default(),
            };
            let is_main = is_main(act) || act == Act::Back && self.shown.what == What::Left;
            let spec = Spec { label, is_small: act.is_beside(), is_main };
            let width = style.width(act, &spec, window);
            (act, spec, width)
        });
        let list: Vec<_> = list.collect();
        match room {
            Some(room) => fitted(list, room, style.height()),
            None => list,
        }
    }

    /// Under the words: under each other from the top's foot up, or in one row.
    pub(super) fn buttons(&mut self, layout: &Layout, moves: bool, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let is_stacked = layout.is_stacked();
        let mut list = self.acts(Style::Tall, (!is_stacked).then_some(layout.words.width), window, cx);
        let (high, gap) = (Style::Tall.height(), Layout::GAP);
        let rows = |list: &[(Act, Spec, f64)]| list.iter().filter(|(act, ..)| !act.is_beside()).count().max(1) as f64;
        // The way back only comes along where it doesn't reach the words.
        if is_stacked && rows(&list) * (high + gap) > layout.words.height - self.top.words_end - 8.0 {
            list.retain(|(act, spec, _)| *act != Act::Back || spec.is_main);
        }
        let rows = if is_stacked { rows(&list) as usize } else { 1 };
        let (mut x, mut row) = (0.0, 0);
        let mut items = Vec::new();
        for (at, (act, spec, width)) in list.into_iter().enumerate() {
            if at > 0 && is_stacked && !act.is_beside() {
                (x, row) = (0.0, row + 1);
            }
            let y = layout.words.max_y() - (rows - row) as f64 * (high + gap) + gap;
            items.push((act, Rect::new(layout.words.x + x, y, width, high), spec));
            x += width + gap;
        }
        let keys: Vec<_> = items.iter().map(|(act, ..)| *act).collect();
        let is_other = moves && keys != self.top.act_keys;
        self.top.act_keys = keys;
        let seen = self.top.acts.follow(items, is_other, window);
        seen.into_iter()
            .map(|one| {
                let place = div().absolute().left(pt(one.at.x)).top(pt(one.at.y)).opacity(one.shown);
                place.child(self.act_button(one.key, &one.data, Style::Tall, one.index.is_some(), cx)).into_any_element()
            })
            .collect()
    }

    /// A button that leaves is only to be seen.
    pub(crate) fn act_button(&self, act: Act, spec: &Spec, style: Style, is_live: bool, cx: &mut Context<Self>) -> AnyElement {
        let id: &'static str = match act {
            Act::PutOn => "put on",
            Act::Which => "which",
            Act::PutFirst => "put first",
            Act::Again => "again",
            Act::Back => "back",
            Act::ChooseAgain => "choose again",
            Act::Delete => "delete",
            Act::Shuffle => "shuffle",
            Act::Skip => "skip",
            Act::Studio => "studio",
            Act::Use => "use shape",
            Act::Open => "open",
            Act::Add => "add",
            Act::More => "more",
        };
        let mut own = button(id, spec.label.clone());
        if style == Style::Tall {
            own = own.tall();
        }
        if spec.is_main {
            own = own.main();
        }
        if let Some(symbol) = act.symbol() {
            own = own.icon(symbol);
        }
        if spec.is_small {
            own = own.icon_only();
        }
        if !is_live {
            return own.into_any_element();
        }
        let place = |own: AnyElement| {
            // What is pressed here isn't pressed on the bar behind it.
            let place = div().id(SharedString::from(format!("{id} place")));
            place.on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(own).into_any_element()
        };
        let desk = self.wall.update(cx, |wall, cx| wall.desk(cx));
        match act {
            Act::Which => {
                let showing = self.shown.showing.clone();
                let menu = menu("which menu", move |_| own);
                place(menu.items(move |_, cx| showing.as_ref().map(|one| desk.displays(one, cx)).unwrap_or_default()).into_any_element())
            }
            Act::Add => {
                let ids: Vec<_> = self.shown.picture().cloned().into_iter().collect();
                place(menu("add menu", move |_| own).items(move |_, cx| desk.add(&ids, cx)).into_any_element())
            }
            Act::More => {
                let page = cx.weak_entity();
                let rows = move |_: &mut Window, cx: &mut gpui::App| page.update(cx, |own, cx| own.more(cx)).unwrap_or_default();
                place(menu("more menu", move |_| own).items(rows).into_any_element())
            }
            _ => {
                let own = match act {
                    Act::PutOn => own.tip(self.put_on_tip(cx)),
                    Act::Skip => own.tip(self.skip_tip(cx)),
                    _ => own,
                };
                place(own.on_click(cx.listener(move |own, _, _, cx| own.act(act, cx))).into_any_element())
            }
        }
    }

    fn put_on_tip(&self, cx: &Context<Self>) -> String {
        let model = self.model.read(cx);
        let display = self.shown.display.as_deref().and_then(|id| model.displays().iter().find(|display| display.id == id));
        match display {
            Some(display) => format!("On {} (return)", display.name),
            None if model.displays().len() > 1 => "On every display (return)".into(),
            None => "On your desktop (return)".into(),
        }
    }

    /// What comes, when a click on Skip would bring it.
    fn skip_tip(&self, cx: &Context<Self>) -> String {
        let (model, display) = (self.model.read(cx), self.shown.display.as_deref());
        let light = model.skipped(display).and_then(|running| running.held_light).map(|light| light.title().to_owned());
        let next = || Some(model.picture(&model.showing(display)?.next?.picture)?.name.clone());
        light.or_else(next).map_or("Skip".into(), |name| format!("Skip to {name}"))
    }

    fn act(&mut self, act: Act, cx: &mut Context<Self>) {
        match act {
            Act::PutOn => self.put_on(cx),
            Act::PutFirst => self.put_on_first(cx),
            Act::Again => self.change(cx, WallpaperModel::go_on_again),
            Act::Back => self.go_back(cx),
            Act::ChooseAgain => {
                if let Some(id) = self.shown.picture().cloned() {
                    choose_again(&id, &self.model, cx);
                }
            }
            Act::Delete => {
                let id = self.shown.picture().cloned();
                self.change(cx, |model, cx| model.delete_from_library(id.as_slice(), cx));
            }
            Act::Shuffle => self.open(Route::Shuffle, cx),
            Act::Skip => self.skip(cx),
            Act::Studio => {
                if let Some(id) = self.shown.picture().cloned() {
                    self.wall.update(cx, |wall, cx| wall.open_studio(&id, cx));
                }
            }
            Act::Use => {
                if let Some(recipe) = self.shown.recipe.clone() {
                    self.change(cx, |model, cx| model.ask_about_shapes(model.waits_for(&recipe), cx));
                }
            }
            Act::Open => {
                if let Some(id) = self.shown.collection().cloned() {
                    self.open_shown(&id, cx);
                }
            }
            Act::Which | Act::Add | Act::More => {}
        }
    }

    /// Everything a right click on its tile offers. While a collection is on, for the picture that is up as well.
    pub(crate) fn more(&mut self, cx: &mut Context<Self>) -> Vec<Item> {
        let desk = self.wall.update(cx, |wall, cx| wall.desk(cx));
        let chosen = Vec::new();
        let picture = |slot: &PictureSlot, cx: &Context<Self>| {
            let mut rows = desk.slot(slot, &chosen, Face::Library, cx);
            rows.extend(self.finishes(&slot.picture, cx));
            rows
        };
        match (self.shown.collection(), &self.shown.slot) {
            (Some(collection), Some(slot)) => {
                let name = self.model.read(cx).picture(&slot.picture).map(|one| one.name.clone()).unwrap_or_default();
                let mut rows = desk.collection(collection, cx);
                rows.splice(0..0, [item(short(&name)).more(picture(slot, cx)), line_item()]);
                rows
            }
            (Some(collection), None) => desk.collection(collection, cx),
            (None, Some(slot)) => picture(slot, cx),
            (None, None) => Vec::new(),
        }
    }

    /// A photo as it is can go through all finishes at once.
    fn finishes(&self, id: &str, cx: &Context<Self>) -> Option<Item> {
        let picture = self.model.read(cx).picture(id)?;
        let is_plain = picture.recipe.is_plain_photo() && !self.shown.is_missing;
        let photo = picture.recipe.photo().filter(|_| is_plain)?.clone();
        let (name, page) = (picture.name.clone(), cx.weak_entity());
        Some(item("See it in twelve finishes").on_pick(move |_, cx| {
            let hand = PhotoInHand::new(photo.clone(), name.clone());
            page.update(cx, |own, cx| {
                own.change(cx, |model, _| model.photo_in_hand = Some(hand));
                own.open(Route::Photo, cx);
            })
            .ok();
        }))
    }
}

fn is_main(act: Act) -> bool {
    matches!(act, Act::PutOn | Act::PutFirst | Act::Again | Act::ChooseAgain | Act::Shuffle)
}

/// A name on a button or in a menu.
fn short(name: &str) -> String {
    freshcoat_model::HomeText::short(name, 24)
}

#[cfg(test)]
mod tests {
    use freshcoat_kit::{PictureSlot, Showing};

    use super::*;

    fn shown(what: What, showing: Showing) -> Shown {
        Shown { what, showing: Some(showing), slot: Some(PictureSlot::new("a")), ..Shown::default() }
    }

    #[test]
    fn the_buttons_say_what_can_be_done_with_the_one_on_top() {
        use Act::*;
        let (picture, collection) = (Showing::Picture("a".into()), Showing::Collection("c".into()));
        assert_eq!(acts(&shown(What::On, collection.clone()), false, true), [Skip, Studio, More]);
        assert_eq!(acts(&shown(What::On, picture.clone()), false, false), [Studio, More]);
        assert_eq!(acts(&shown(What::Picked, picture.clone()), false, true), [PutOn, Studio, Add, More]);
        assert_eq!(acts(&shown(What::Picked, picture), true, false), [PutOn, Which, Studio, Add, More]);
        assert_eq!(acts(&shown(What::Picked, collection.clone()), false, false), [PutOn, Open, More]);
        let empty = Shown { slot: None, ..shown(What::Picked, collection) };
        assert_eq!(acts(&empty, true, false), [Open, More]);
        assert_eq!(acts(&Shown { slot: None, what: What::On, ..empty }, false, false), [Open, More]);
        assert_eq!(acts(&Shown::default(), false, false), [Shuffle]);
        let first = Shown { first: Some(("c".into(), "C".into())), ..Shown::default() };
        assert_eq!(acts(&first, false, false), [PutFirst]);
        let left = Shown { what: What::Left, ..first };
        assert_eq!(acts(&left, false, false), [PutFirst]);
        assert_eq!(acts(&Shown { again: Some("Flow".into()), ..left }, false, false), [Again]);
    }

    #[test]
    fn without_its_photo_only_what_works_is_there() {
        use Act::*;
        let (picture, collection) = (Showing::Picture("a".into()), Showing::Collection("c".into()));
        let missing = |what, showing: &Showing| Shown { is_missing: true, ..shown(what, showing.clone()) };
        assert_eq!(acts(&missing(What::Picked, &picture), true, false), [ChooseAgain, Delete, More]);
        assert_eq!(acts(&missing(What::On, &picture), false, false), [ChooseAgain, Delete, More]);
        assert_eq!(acts(&missing(What::On, &collection), false, true), [ChooseAgain, Skip, Delete, More]);
        assert_eq!(acts(&missing(What::Picked, &collection), false, true), [ChooseAgain, Open, More]);
    }

    #[test]
    fn where_there_is_little_room_the_menu_has_the_rest() {
        let one = |act: Act, width: f64| (act, Spec { label: "".into(), is_small: false, is_main: false }, width);
        let all = || vec![one(Act::PutOn, 100.0), one(Act::Studio, 230.0), one(Act::Add, 190.0), one(Act::More, 46.0)];
        let left = |room: f64| fitted(all(), room, 46.0).into_iter().map(|(act, spec, _)| (act, spec.is_small)).collect::<Vec<_>>();
        assert_eq!(left(700.0).len(), 4);
        assert_eq!(left(420.0), [(Act::PutOn, false), (Act::Studio, false), (Act::More, false)]);
        assert_eq!(left(300.0), [(Act::PutOn, false), (Act::Studio, true), (Act::More, false)]);
    }
}

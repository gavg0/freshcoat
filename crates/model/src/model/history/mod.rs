//! What was done, step by step, and the way back. All that a hand does in one go is one step, whichever page it was on: the
//! documents as they were, and as they are since. It ends with Freshcoat. What was deleted waits longer, see `deleted`.

mod agents;
mod names;
mod turn;

use std::time::{Duration, Instant};

use freshcoat_kit::{CollectionID, Date, DesktopState, KeptShape, Picture, PictureID, Recipe, WallpaperCollection};
use freshcoat_render::AccentSetup;
use gpui::{Context, SharedString};

use self::turn::Turn;
use super::{Before, Notice, WallpaperModel, desktop::what_is_on};

/// So many steps back.
const MOST: usize = 30;
/// Changes of one setting closer than this are one step.
const ONE_GO: Duration = Duration::from_secs(3);

/// One thing that was changed: as it was, and as it is since.
#[derive(Clone)]
pub(super) enum Part {
    Picture(Box<Picture>, Box<Picture>),
    Collection(Box<WallpaperCollection>, Box<WallpaperCollection>),
    Desktop(Box<Before>, Box<DesktopState>),
    Accent(AccentSetup, AccentSetup),
    /// Whether the accent followed the picture before.
    Follows(bool),
    /// Whether pictures moved on the lock screen before.
    Moves(bool),
    /// How the collections are sorted.
    Order(Vec<CollectionID>, Vec<CollectionID>),
    /// A shape file. None: there was none.
    Shape {
        id: String,
        before: Option<KeptShape>,
        after: Option<KeptShape>,
    },
}

struct Step {
    /// "Delete IMG 4413"
    title: String,
    setting: Option<&'static str>,
    parts: Vec<Part>,
    at: Instant,
    /// The one that offered the way back.
    notice: Option<u64>,
    /// The agents who did it. Empty: a hand.
    by: Vec<String>,
}

#[derive(Default)]
pub(super) struct History {
    done: Vec<Step>,
    undone: Vec<Step>,
    /// What this go has changed so far, since when, and how many notices there had been.
    open: Option<(Vec<Part>, Instant, u64)>,
    /// Nothing is written down: a way back is being taken, or Freshcoat does something by itself.
    quiet: usize,
    /// The way back that was just taken threw something away for good.
    is_final: bool,
    /// A pull across many pictures is going on, and when its step began.
    pull: Option<Option<Instant>>,
    agents: agents::Agents,
}

impl History {
    fn push(&mut self, step: Step) {
        self.done.push(step);
        let over = self.done.len().saturating_sub(MOST);
        self.done.drain(..over);
    }

    pub fn ends_here(&mut self) {
        self.is_final = true;
    }

    pub fn is_quiet(&self) -> bool {
        self.quiet > 0
    }

    pub fn can_go_on(&mut self) {
        self.is_final = false;
    }

    /// Every picture a step could bring back.
    pub fn recipes(&self) -> impl Iterator<Item = &Recipe> {
        self.recipes_without(&[])
    }

    /// The same, but for the steps of these.
    pub fn recipes_without(&self, pictures: &[Picture]) -> impl Iterator<Item = &Recipe> {
        let steps = self.done.iter().chain(&self.undone);
        steps
            .flat_map(|step| &step.parts)
            .filter_map(|part| match part {
                Part::Picture(before, after) if pictures.iter().all(|own| own.id != after.id) => Some([&before.recipe, &after.recipe]),
                _ => None,
            })
            .flatten()
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Back,
    Again,
}

/// The document of something that wasn't there: deleted the moment it was made. It doesn't count as deleted later on.
pub(super) fn was_never_there(created: Date, deleted: Option<Date>) -> bool {
    deleted.is_some_and(|deleted| deleted <= created)
}

impl Part {
    /// How it is told apart from the others of its step.
    fn id(&self) -> (u8, &str) {
        match self {
            Self::Picture(_, after) => (0, &after.id),
            Self::Collection(_, after) => (1, &after.id),
            Self::Desktop(..) => (2, ""),
            Self::Accent(..) => (3, ""),
            Self::Follows(_) => (4, ""),
            Self::Moves(_) => (5, ""),
            Self::Order(..) => (6, ""),
            Self::Shape { id, .. } => (7, id),
        }
    }

    /// The same thing was changed once more.
    fn goes_on(&mut self, later: Self) {
        match (self, later) {
            (Self::Picture(_, after), Self::Picture(_, now)) => *after = now,
            (Self::Collection(_, after), Self::Collection(_, now)) => *after = now,
            (Self::Desktop(_, after), Self::Desktop(_, now)) => *after = now,
            (Self::Accent(_, after), Self::Accent(_, now)) => *after = now,
            (Self::Order(_, after), Self::Order(_, now)) => *after = now,
            (Self::Shape { after, .. }, Self::Shape { after: now, .. }) => *after = now,
            // Switched back: `is_nothing` can't know, but taking it back twice changes nothing either.
            _ => {}
        }
    }

    fn is_nothing(&self) -> bool {
        match self {
            Self::Picture(before, after) => after.turned(after, before) == **after,
            Self::Collection(before, after) => after.turned(after, before) == **after,
            Self::Desktop(before, after) => is_same_desktop(before.state(), after),
            Self::Accent(before, after) => before == after,
            Self::Order(before, after) => before == after,
            Self::Shape { before, after, .. } => before == after,
            Self::Follows(_) | Self::Moves(_) => false,
        }
    }
}

/// What is set where, and how far it is.
pub(super) fn is_same_desktop(one: &DesktopState, other: &DesktopState) -> bool {
    let each = |state: &DesktopState| -> Vec<_> {
        state.displays.iter().filter_map(|(id, memory)| Some((id.clone(), memory.running.clone()?))).collect()
    };
    (one.separate, &one.shared) == (other.separate, &other.shared) && each(one) == each(other)
}

impl WallpaperModel {
    /// Writes down a change that was just made. What comes until this go is over is the same step.
    pub(super) fn note(&mut self, part: Part, cx: &mut Context<Self>) {
        if self.history.quiet > 0 {
            return;
        }
        let said = self.notices;
        let is_first = self.history.open.is_none();
        let (parts, ..) = self.history.open.get_or_insert_with(|| (Vec::new(), Instant::now(), said));
        match parts.iter_mut().find(|known| known.id() == part.id()) {
            Some(known) => known.goes_on(part),
            None => parts.push(part),
        }
        if is_first {
            let own = cx.weak_entity();
            cx.defer(move |cx| _ = own.update(cx, Self::end_step));
        }
    }

    /// What `change` does can't be taken back: it takes something back itself, or nobody asked for it.
    pub(super) fn quietly<T>(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Self, &mut Context<Self>) -> T) -> T {
        self.history.quiet += 1;
        let done = change(self, cx);
        self.history.quiet -= 1;
        done
    }

    pub(super) fn end_step(&mut self, cx: &mut Context<Self>) {
        let Some((mut parts, at, said)) = self.history.open.take() else { return };
        parts.retain(|part| !part.is_nothing());
        if parts.is_empty() {
            return;
        }
        if let Some(who) = self.history.agents.acting.clone() {
            return self.end_agents_step(who, parts, at, cx);
        }
        let mut at = at;
        if let Some(begun) = self.history.pull
            && let Some(own) = self.history.done.pop_if(|last| Some(last.at) == begun)
        {
            let mut all = own.parts;
            for part in parts {
                match all.iter_mut().find(|known| known.id() == part.id()) {
                    Some(known) => known.goes_on(part),
                    None => all.push(part),
                }
            }
            all.retain(|part| !part.is_nothing());
            if all.is_empty() {
                return cx.notify();
            }
            (parts, at) = (all, own.at);
        }
        let names::Title { text: title, setting } = names::title(&parts, self);
        let notice = self.notice.as_ref().filter(|notice| notice.offers_undo());
        let (notice, was_up) = (notice.filter(|notice| notice.id > said).map(|notice| notice.id), said);
        self.history.undone.clear();
        let is_same = |last: &&mut Step| {
            let ids = |parts: &[Part]| parts.iter().map(|part| (part.id().0, part.id().1.to_owned())).collect::<Vec<_>>();
            let goes_on = last.at.elapsed() < ONE_GO || last.notice == Some(was_up) && notice.is_some();
            setting.is_some() && last.setting == setting && last.title == title && goes_on && ids(&last.parts) == ids(&parts)
        };
        if let Some(last) = self.history.done.last_mut().filter(is_same) {
            last.parts.iter_mut().zip(parts).for_each(|(known, part)| known.goes_on(part));
            (last.at, last.notice) = (at, notice.or(last.notice));
            self.history.done.pop_if(|last| last.parts.iter().all(Part::is_nothing));
        } else {
            if notice.is_none() {
                self.keep_from(&parts, cx);
            }
            self.history.push(Step { title, setting, parts, at, notice, by: Vec::new() });
            if let Some(pull) = &mut self.history.pull {
                *pull = Some(at);
            }
        }
        cx.notify();
    }

    /// From here to `end_pull` everything is one step, however many goes it takes: one pull across many pictures.
    pub fn begin_pull(&mut self, cx: &mut Context<Self>) {
        self.end_step(cx);
        self.history.pull = Some(None);
    }

    pub fn end_pull(&mut self, cx: &mut Context<Self>) {
        self.end_step(cx);
        self.history.pull = None;
    }

    /// The Undo on screen takes its pictures out as they came. What was made of one since would be lost, so it goes.
    fn keep_from(&mut self, parts: &[Part], cx: &mut Context<Self>) {
        let Some(notice) = self.notice.as_ref().filter(|notice| notice.offers_undo()).map(|notice| notice.id) else { return };
        let is_picture = |part: &&Part| matches!(part, Part::Picture(..));
        let mut own = self.history.done.iter().filter(|step| step.notice == Some(notice)).flat_map(|step| &step.parts).filter(is_picture);
        if own.any(|own| parts.iter().any(|part| part.id() == own.id())) {
            self.end_way_back(notice, cx);
        }
    }

    /// As if Freshcoat had just been opened.
    pub(crate) fn forget_steps(&mut self) {
        self.history = History::default();
    }

    // The way back ------------------------------------------------------------------------------------------------------

    fn now_picture(&self, from: &Picture, to: &Picture) -> Option<Picture> {
        let gone = || [from, to].into_iter().find(|picture| picture.deleted_at.is_some()).cloned();
        self.picture(&from.id).cloned().or_else(gone)
    }

    fn now_collection(&self, from: &WallpaperCollection, to: &WallpaperCollection) -> Option<WallpaperCollection> {
        let gone = || [from, to].into_iter().find(|collection| collection.deleted_at.is_some()).cloned();
        self.collection(&from.id).cloned().or_else(gone)
    }

    /// The document as it would be afterwards. None when nothing of it is left to change.
    fn next_picture(&self, from: &Picture, to: &Picture) -> Option<Picture> {
        let now = self.now_picture(from, to)?;
        Some(now.turned(from, to)).filter(|next| *next != now)
    }

    fn next_collection(&self, from: &WallpaperCollection, to: &WallpaperCollection) -> Option<WallpaperCollection> {
        let now = self.now_collection(from, to)?;
        Some(now.turned(from, to)).filter(|next| *next != now)
    }

    fn would_change(&self, part: &Part, way: Way) -> bool {
        match (part, way) {
            (Part::Picture(before, after), Way::Back) => self.next_picture(after, before).is_some(),
            (Part::Picture(before, after), Way::Again) => self.next_picture(before, after).is_some(),
            (Part::Collection(before, after), Way::Back) => self.next_collection(after, before).is_some(),
            (Part::Collection(before, after), Way::Again) => self.next_collection(before, after).is_some(),
            (Part::Desktop(before, after), Way::Back) => {
                what_is_on(&self.state) == what_is_on(after) && !is_same_desktop(&self.state, before.state())
            }
            (Part::Desktop(before, after), Way::Again) => {
                what_is_on(&self.state) == what_is_on(before.state()) && !is_same_desktop(&self.state, after)
            }
            (Part::Accent(before, after), Way::Back) => before != after && self.driver.accent_setup() == *after,
            (Part::Accent(before, after), Way::Again) => before != after && self.driver.accent_setup() == *before,
            (Part::Follows(before), way) => (self.accent_follows() == *before) == (way == Way::Again),
            (Part::Moves(before), way) => (self.moves_on_lock_screen() == *before) == (way == Way::Again),
            (Part::Order(before, after), Way::Back) => before != after && self.settings.collection_order == *after,
            (Part::Order(before, after), Way::Again) => before != after && self.settings.collection_order == *before,
            (Part::Shape { id, before, after }, way) => {
                let from = if way == Way::Back { after } else { before };
                before != after && self.shape_text(id).as_ref() == from.as_ref().map(|kept| &kept.text)
            }
        }
    }

    fn would_step(&self, step: &Step, way: Way) -> bool {
        step.parts.iter().any(|part| self.would_change(part, way))
    }

    /// False when it couldn't be saved. That was said.
    fn go_part(&mut self, part: &Part, way: Way, cx: &mut Context<Self>) -> bool {
        if !self.would_change(part, way) {
            return true;
        }
        let ways = |before: bool| if way == Way::Back { before } else { !before };
        match part {
            Part::Picture(before, after) => {
                let next = if way == Way::Back { self.next_picture(after, before) } else { self.next_picture(before, after) };
                next.is_none_or(|next| self.save_picture(&next, cx))
            }
            Part::Collection(before, after) => {
                let next = if way == Way::Back { self.next_collection(after, before) } else { self.next_collection(before, after) };
                next.is_none_or(|next| self.save_collection(&next, cx))
            }
            Part::Desktop(before, _) if way == Way::Back => self.bring_back(before, cx),
            Part::Desktop(_, after) => self.write(self.as_at(after), true, cx),
            Part::Accent(before, after) => {
                self.take_accent(if way == Way::Back { before } else { after }, cx);
                true
            }
            Part::Follows(before) => {
                self.set_accent_follows(ways(*before), cx);
                self.accent_follows() == ways(*before)
            }
            Part::Moves(before) => {
                self.set_moves_on_lock_screen(ways(*before), cx);
                self.moves_on_lock_screen() == ways(*before)
            }
            Part::Order(before, after) => self.set_collection_order(if way == Way::Back { before } else { after }.clone(), cx),
            Part::Shape { id, before, after } => self.turn_shape(id, if way == Way::Back { before } else { after }.as_ref(), cx),
        }
    }

    /// Walks one step. When it gets stuck it stays where it was, so what is left can be tried again.
    fn walk(&mut self, step: Step, way: Way, cx: &mut Context<Self>) {
        let said = self.notices;
        let (mut worked, mut has_begun) = (true, false);
        self.quietly(cx, |model, cx| {
            let mut parts: Vec<&Part> = step.parts.iter().collect();
            if way == Way::Back {
                // A collection lets go of a picture before that goes.
                parts.reverse();
            }
            for part in parts {
                if !model.go_part(part, way, cx) {
                    worked = false;
                    break;
                }
                has_begun = true;
            }
        });
        self.follow_taught(cx);
        // As the menu says it.
        let what = step.title.clone();
        if !worked {
            if has_begun {
                self.done_in_part(if way == Way::Back { "undone" } else { "done again" }, cx);
            }
            if way == Way::Back { self.history.done.push(step) } else { self.history.undone.push(step) }
        } else if way == Way::Back {
            self.history.undone.push(step);
            // Something about your own wallpaper may stand there: it says why it isn't what one expects.
            if self.notices == said {
                self.show_with(format!("Undone: {what}"), "Redo", cx, |model, cx| _ = model.redo(cx));
            }
        } else {
            self.history.done.push(step);
            if self.notices == said {
                self.show(format!("Done again: {what}"), cx);
            }
        }
        cx.notify();
    }

    /// The last step that still changes something. One that nothing is left of is skipped: its pictures were changed by
    /// somebody else since.
    fn last_step(&self) -> Option<usize> {
        self.history.done.iter().rposition(|step| self.would_step(step, Way::Back))
    }

    /// The Undo on screen, unless something was done since.
    fn undo_on_screen(&self) -> Option<&Notice> {
        let notice = self.notice.as_ref().filter(|notice| notice.offers_undo())?;
        let last = self.last_step().map(|last| &self.history.done[last]);
        last.is_none_or(|last| last.notice == Some(notice.id) || last.at < notice.at).then_some(notice)
    }

    /// Presses the Undo on screen, or goes one step back. False when there is none.
    pub fn undo(&mut self, cx: &mut Context<Self>) -> bool {
        self.end_step(cx);
        if self.undo_on_screen().is_some() {
            self.perform_notice(cx);
            return true;
        }
        let Some(last) = self.last_step() else { return false };
        self.history.done.truncate(last + 1);
        if let Some(step) = self.history.done.pop() {
            self.walk(step, Way::Back, cx);
        }
        true
    }

    /// Does again what was just taken back. False when there is nothing, or when something else was done since.
    pub fn redo(&mut self, cx: &mut Context<Self>) -> bool {
        self.end_step(cx);
        while let Some(step) = self.history.undone.pop() {
            if self.would_step(&step, Way::Again) {
                self.walk(step, Way::Again, cx);
                return true;
            }
        }
        false
    }

    /// What `undo` takes back: "Delete IMG 4413". Empty for something without a name.
    pub fn undo_title(&self) -> Option<SharedString> {
        let title = |step: &Step| SharedString::from(step.title.clone());
        if let Some(notice) = self.undo_on_screen() {
            let own = self.history.done.iter().rfind(|step| step.notice == Some(notice.id));
            return Some(own.map(title).unwrap_or_default());
        }
        self.last_step().map(|last| title(&self.history.done[last]))
    }

    pub fn redo_title(&self) -> Option<SharedString> {
        self.history.undone.iter().rfind(|step| self.would_step(step, Way::Again)).map(|step| step.title.clone().into())
    }

    /// Since when what `undo` takes back is there. A page with steps of its own takes back the newer of the two.
    pub fn undo_at(&self) -> Option<Instant> {
        self.notice_undo_at().or_else(|| self.last_step().map(|last| self.history.done[last].at))
    }

    /// The same, only for an Undo that is on screen.
    pub fn notice_undo_at(&self) -> Option<Instant> {
        self.undo_on_screen().map(|notice| notice.at)
    }

    /// The Undo on screen did what its step would do, so that is over too.
    pub(super) fn end_undone(&mut self, notice: u64, cx: &mut Context<Self>) {
        let is_final = std::mem::take(&mut self.history.is_final);
        let worked = self.notice.as_ref().is_none_or(|notice| !notice.is_problem);
        // One that belongs to none said the last one in other words.
        let own = self.history.done.iter().rposition(|step| step.notice == Some(notice));
        let is_over = |own: &usize| worked && self.history.done[*own].notice == Some(notice);
        let Some(own) = own.or(self.history.done.len().checked_sub(1)) else { return };
        if !is_over(&own) && self.would_step(&self.history.done[own], Way::Back) {
            return;
        }
        let was_last = own + 1 == self.history.done.len();
        let step = self.history.done.remove(own);
        if was_last && !is_final && !self.would_step(&step, Way::Back) {
            self.history.undone.push(step);
        }
        cx.notify();
    }

    /// The last steps, when they were taken back some other way.
    pub(super) fn drop_spent_steps(&mut self) {
        while self.history.done.last().is_some_and(|step| !self.would_step(step, Way::Back)) {
            self.history.done.pop();
        }
    }

    /// The step with this notice. It is over when something took it back in the meantime.
    pub(super) fn undo_step(&mut self, notice: u64, cx: &mut Context<Self>) {
        let own = self.history.done.iter().rposition(|step| step.notice == Some(notice));
        if let Some(own) = own.filter(|own| self.would_step(&self.history.done[*own], Way::Back)) {
            let step = self.history.done.remove(own);
            self.walk(step, Way::Back, cx);
        }
    }

    /// These are gone for good, so no step brings them back.
    pub(super) fn forget_steps_of(&mut self, ids: &[String]) {
        for steps in [&mut self.history.done, &mut self.history.undone] {
            for step in steps.iter_mut() {
                step.parts.retain(|part| !matches!(part.id(), (0 | 1, id) if ids.iter().any(|gone| gone == id)));
            }
            steps.retain(|step| !step.parts.is_empty());
        }
    }

    /// The ones that came with a file, which are on disk before anybody here knows of them.
    pub(super) fn note_came(&mut self, pictures: &[PictureID], collections: &[String], cx: &mut Context<Self>) {
        for picture in pictures.iter().filter_map(|id| self.picture(id)).cloned().collect::<Vec<_>>() {
            self.note(Part::Picture(Box::new(never_there(&picture)), Box::new(picture)), cx);
        }
        for collection in collections.iter().filter_map(|id| self.collection(id)).cloned().collect::<Vec<_>>() {
            let never = WallpaperCollection { deleted_at: Some(collection.created_at), ..collection.clone() };
            self.note(Part::Collection(Box::new(never), Box::new(collection)), cx);
        }
    }
}

pub(super) fn never_there(picture: &Picture) -> Picture {
    Picture { deleted_at: Some(picture.created_at), ..picture.clone() }
}

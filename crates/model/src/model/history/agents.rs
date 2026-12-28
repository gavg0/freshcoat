//! What agents did: one step and one line for all of it, however many calls it took.

use std::time::{Duration, Instant};

use gpui::Context;

use super::{Part, Step, was_never_there};
use crate::{
    HomeText, WallpaperModel,
    model::{notices::UNDO, photos::count},
};

/// After a pause as long as this, what comes is another step.
const PAUSE: Duration = Duration::from_secs(180);
/// While they are at work their line stays.
const STAYS: u64 = 20;
const LONGEST: usize = 28;

#[derive(Default)]
pub(super) struct Agents {
    /// Who asked for what happens right now.
    pub acting: Option<String>,
    heard: Option<Instant>,
    /// Its line had no room so far.
    is_unsaid: bool,
}

impl WallpaperModel {
    /// What `change` does was asked for by an agent of this name: it joins the step of what agents did before.
    pub fn as_agent<T>(&mut self, who: &str, cx: &mut Context<Self>, change: impl FnOnce(&mut Self, &mut Context<Self>) -> T) -> T {
        self.end_step(cx);
        self.history.agents.acting = Some(who.to_owned());
        let done = change(self, cx);
        self.end_step(cx);
        self.history.agents.acting = None;
        self.agent_called(cx);
        done
    }

    /// Inside of `as_agent`.
    pub(in crate::model) fn is_agent(&self) -> bool {
        self.history.agents.acting.is_some()
    }

    /// An agent asked for something, or is still at it.
    pub fn agent_called(&mut self, cx: &mut Context<Self>) {
        self.history.agents.heard = Some(Instant::now());
        let own = self.history.done.iter().rfind(|step| !step.by.is_empty()).and_then(|step| step.notice);
        if own.is_some() && self.notice.as_ref().map(|notice| notice.id) == own {
            self.end_notice_after(STAYS, cx);
        }
    }

    /// What the last step of agents came to: "made 9 pictures and the collection Night Rain".
    pub fn agents_did(&self) -> Option<String> {
        self.history.done.iter().rfind(|step| !step.by.is_empty()).map(|step| did(&step.parts, self))
    }

    pub(super) fn end_agents_step(&mut self, who: String, parts: Vec<Part>, at: Instant, cx: &mut Context<Self>) {
        self.history.undone.clear();
        let goes_on = self.history.agents.heard.is_some_and(|heard| heard.elapsed() < PAUSE);
        match self.history.done.last_mut().filter(|last| goes_on && !last.by.is_empty()) {
            Some(last) => {
                for part in parts {
                    match last.parts.iter_mut().find(|known| known.id() == part.id()) {
                        Some(known) => known.goes_on(part),
                        None => last.parts.push(part),
                    }
                }
                last.at = at;
                if !last.by.contains(&who) {
                    last.by.push(who);
                }
                last.title = format!("What {} Did", all(&last.by));
                self.history.done.pop_if(|last| last.parts.iter().all(Part::is_nothing));
            }
            None => {
                self.keep_from(&parts, cx);
                self.history.push(Step { title: format!("What {who} Did"), setting: None, parts, at, notice: None, by: vec![who] });
            }
        }
        self.history.agents.is_unsaid = true;
        self.say_agents(cx);
        cx.notify();
    }

    /// Their line. What a hand has just done keeps its own, and an empty room isn't told anything.
    pub(in crate::model) fn say_agents(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.history.agents.is_unsaid || !self.has_open_page() {
            return false;
        }
        let Some(at) = self.history.done.iter().rposition(|step| !step.by.is_empty()) else {
            self.history.agents.is_unsaid = false;
            return false;
        };
        let step = &self.history.done[at];
        let (own, text) = (step.notice, format!("{} {}", all(&step.by), did(&step.parts, self)));
        match &mut self.notice {
            Some(notice) if Some(notice.id) == own => {
                notice.text = text.into();
                self.end_notice_after(STAYS, cx);
            }
            Some(notice) if Some(notice.id) != self.progress => return false,
            _ => {
                let id = self.notices + 1;
                self.show_for(text, UNDO, STAYS, cx, move |model, cx| model.undo_step(id, cx));
                self.history.done[at].notice = Some(id);
            }
        }
        self.history.agents.is_unsaid = false;
        true
    }
}

/// "Claude Code and Codex"
fn all(names: &[String]) -> String {
    listed(names.to_vec())
}

fn listed(mut words: Vec<String>) -> String {
    match words.pop() {
        None => String::new(),
        Some(last) if words.is_empty() => last,
        Some(last) => format!("{} and {last}", words.join(", ")),
    }
}

/// "the picture Slow Water", "9 pictures"
fn named(names: &[&str], what: &str) -> Option<String> {
    match names {
        [] => None,
        [one] => Some(format!("the {what} {}", HomeText::short(one, LONGEST))),
        many => Some(count(many.len(), what)),
    }
}

fn did(parts: &[Part], model: &WallpaperModel) -> String {
    #[derive(Default)]
    struct Names<'a> {
        pictures: Vec<&'a str>,
        collections: Vec<&'a str>,
        shapes: Vec<&'a str>,
    }
    let [mut made, mut changed, mut deleted] = [(); 3].map(|()| Names::default());
    let mut on_desktop = false;
    for part in parts {
        // None: made and deleted again.
        let into = |was_there: bool, is_there: bool| match (was_there, is_there) {
            (false, true) => Some(0),
            (true, true) => Some(1),
            (true, false) => Some(2),
            (false, false) => None,
        };
        let all = [&mut made, &mut changed, &mut deleted];
        match part {
            _ if part.is_nothing() => {}
            Part::Picture(before, after) => {
                if let Some(of) = into(!was_never_there(after.created_at, before.deleted_at), after.deleted_at.is_none()) {
                    all[of].pictures.push(&after.name);
                }
            }
            Part::Collection(before, after) => {
                if let Some(of) = into(!was_never_there(after.created_at, before.deleted_at), after.deleted_at.is_none()) {
                    all[of].collections.push(&after.name);
                }
            }
            Part::Shape { id, before, after } => {
                let title = freshcoat_kit::Own::checked(id).map_or("shape", |own| own.title());
                if let Some(of) = into(before.is_some(), after.is_some()) {
                    all[of].shapes.push(title);
                }
            }
            Part::Desktop(..) => on_desktop = true,
            Part::Accent(..) | Part::Follows(_) | Part::Moves(_) | Part::Order(..) => {}
        }
    }
    let mut said = Vec::new();
    for (word, names) in [("made", &made), ("changed", &changed), ("deleted", &deleted)] {
        let things = [(&names.shapes, "shape"), (&names.pictures, "picture"), (&names.collections, "collection")];
        let things: Vec<String> = things.into_iter().filter_map(|(names, what)| named(names, what)).collect();
        if !things.is_empty() {
            said.push(format!("{word} {}", listed(things)));
        }
    }
    if on_desktop {
        let up = model.state.shared.iter().filter(|_| !model.state.separate).find_map(|running| model.title_of(&running.showing));
        // Its name was just said.
        let is_known = |name: &str| made.collections == [name] || made.pictures == [name] && made.collections.is_empty();
        said.push(match up {
            Some(name) if is_known(name) => "put it on the desktop".to_owned(),
            Some(name) => format!("put {} on the desktop", HomeText::short(name, LONGEST)),
            None => "changed the desktop".to_owned(),
        });
    }
    if said.is_empty() { "left everything as it was".to_owned() } else { listed(said) }
}

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{Context, SharedString};

use super::WallpaperModel;

pub(super) type Perform = Rc<dyn Fn(&mut WallpaperModel, &mut Context<WallpaperModel>)>;

/// The word on every button that takes something back.
pub(super) const UNDO: &str = "Undo";

/// One line at the bottom of the window.
#[derive(Clone)]
pub struct Notice {
    pub id: u64,
    pub text: SharedString,
    pub is_problem: bool,
    /// "Undo"
    pub action: Option<SharedString>,
    /// A quieter one beside it.
    pub other: Option<SharedString>,
    /// Since when it is there.
    pub(super) at: Instant,
    perform: [Option<Perform>; 2],
}

impl Default for Notice {
    fn default() -> Self {
        Self {
            id: 0,
            text: SharedString::default(),
            is_problem: false,
            action: None,
            other: None,
            at: Instant::now(),
            perform: [None, None],
        }
    }
}

impl Notice {
    pub fn offers_undo(&self) -> bool {
        self.action.as_deref() == Some(UNDO)
    }
}

/// What waits until no other notice is up.
pub(super) struct News {
    pub text: String,
    pub is_problem: bool,
    /// The videos it is about, by hash. When all of them are taken out again nobody needs to hear it.
    pub about: Vec<String>,
}

impl WallpaperModel {
    pub fn show(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.present(text.into(), false, [], 3, cx);
    }

    /// The button stays a little longer, so there is time to press it.
    pub fn show_with(
        &mut self,
        text: impl Into<SharedString>,
        action: impl Into<SharedString>,
        cx: &mut Context<Self>,
        perform: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) {
        self.show_for(text, action, 7, cx, perform);
    }

    pub(super) fn show_for(
        &mut self,
        text: impl Into<SharedString>,
        action: impl Into<SharedString>,
        seconds: u64,
        cx: &mut Context<Self>,
        perform: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) {
        let perform: Perform = Rc::new(perform);
        self.present(text.into(), false, [(action.into(), perform)], seconds, cx);
    }

    /// Says what was just done, and Undo takes all of it back.
    pub fn show_step(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        let id = self.notices + 1;
        self.show_with(text, UNDO, cx, move |model, cx| model.undo_step(id, cx));
    }

    /// `show_step` for what is on: once something else is, there is no way back to offer.
    pub(super) fn show_desktop_step(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.show_step(text, cx);
        self.way_back = self.notice.as_ref().map(|notice| notice.id);
    }

    /// For several at once: `failed` of them couldn't be saved, and the button is about the others.
    pub(super) fn show_some(
        &mut self,
        text: String,
        failed: usize,
        action: &'static str,
        cx: &mut Context<Self>,
        perform: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) {
        if failed == 0 {
            return self.show_with(text, action, cx, perform);
        }
        let perform: Perform = Rc::new(perform);
        self.present(format!("{text}. {failed} more couldn't be saved").into(), true, [(action.into(), perform)], 8, cx);
    }

    pub fn show_problem(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.present(text.into(), true, [], 8, cx);
    }

    pub fn show_problem_with(
        &mut self,
        text: impl Into<SharedString>,
        action: impl Into<SharedString>,
        cx: &mut Context<Self>,
        perform: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) {
        let perform: Perform = Rc::new(perform);
        self.present(text.into(), true, [(action.into(), perform)], 12, cx);
    }

    pub fn dismiss_notice(&mut self, cx: &mut Context<Self>) {
        self.notice_timer = None;
        self.notice = None;
        self.say_next(cx);
        cx.notify();
    }

    /// What this one said is no longer so.
    pub fn drop_notice(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.notice.as_ref().is_some_and(|notice| notice.id == id) {
            self.dismiss_notice(cx);
        }
    }

    /// Something newer would be lost by the way back this notice offers, so it goes.
    pub(super) fn end_way_back(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(notice) = self.notice.as_mut().filter(|notice| notice.id == id) {
            // "Why?" stays.
            (notice.action, notice.perform) = (notice.other.take(), [notice.perform[1].take(), None]);
            if notice.action.is_none() {
                self.end_notice_after(0, cx);
            }
            cx.notify();
        }
    }

    /// For news nobody asked for just now: it takes no other notice's place.
    pub(super) fn say_when_free(&mut self, news: News, cx: &mut Context<Self>) {
        self.later.push(news);
        if self.notice.as_ref().is_none_or(|notice| Some(notice.id) == self.progress) {
            self.say_next(cx);
        }
    }

    /// What agents did, what waited for its turn, or how far the videos are.
    fn say_next(&mut self, cx: &mut Context<Self>) {
        if self.say_agents(cx) {
            return;
        }
        if self.later.is_empty() {
            return self.say_progress(cx);
        }
        let News { text, is_problem, .. } = self.later.remove(0);
        self.present(text.into(), is_problem, [], if is_problem { 8 } else { 3 }, cx);
    }

    /// One notice for all videos, from the first to the last. Every other one goes before it, and it comes back after them.
    pub(super) fn say_progress(&mut self, cx: &mut Context<Self>) {
        let is_up = self.notice.as_ref().is_some_and(|notice| Some(notice.id) == self.progress);
        let Some(text) = self.video_progress(self.progress.is_some()).map(SharedString::from) else {
            self.progress = None;
            if is_up {
                self.notice = None;
                cx.notify();
            }
            return;
        };
        if self.notice.as_ref().is_some_and(|notice| !is_up || notice.text == text) {
            return;
        }
        let id = *self.progress.get_or_insert_with(|| {
            self.notices += 1;
            self.notices
        });
        let perform = [Some(Self::stop_button()), None];
        self.notice_timer = None;
        self.notice = Some(Notice { id, text, is_problem: false, action: Some("Stop".into()), other: None, at: Instant::now(), perform });
        cx.notify();
    }

    /// What the notice's button does.
    pub fn perform_notice(&mut self, cx: &mut Context<Self>) {
        self.perform(0, cx);
    }

    /// What the quieter one beside it does.
    pub fn perform_other(&mut self, cx: &mut Context<Self>) {
        self.perform(1, cx);
    }

    /// A click on the notice of this id. It doesn't count for another one that has taken its place by then.
    pub(crate) fn press_notice(&mut self, id: u64, which: usize, cx: &mut Context<Self>) {
        if self.notice.as_ref().is_some_and(|notice| notice.id == id) {
            self.perform(which, cx);
        }
    }

    fn perform(&mut self, which: usize, cx: &mut Context<Self>) {
        let Some(notice) = self.notice.take() else { return };
        self.notice_timer = None;
        match notice.perform[which].clone() {
            Some(perform) if which == 0 && notice.offers_undo() => {
                self.end_step(cx);
                self.history.can_go_on();
                self.quietly(cx, |model, cx| perform(model, cx));
                self.end_undone(notice.id, cx);
            }
            Some(perform) => perform(self, cx),
            None => {}
        }
        // What it did has the first word.
        if self.notice.is_none() {
            self.say_next(cx);
        }
        cx.notify();
    }

    pub(super) fn present(
        &mut self,
        text: SharedString,
        is_problem: bool,
        actions: impl IntoIterator<Item = (SharedString, Perform)>,
        seconds: u64,
        cx: &mut Context<Self>,
    ) {
        self.notices += 1;
        let mut actions = actions.into_iter();
        let ((action, first), (other, second)) = (actions.next().unzip(), actions.next().unzip());
        self.notice = Some(Notice { id: self.notices, text, is_problem, action, other, at: Instant::now(), perform: [first, second] });
        self.end_notice_after(seconds, cx);
        cx.notify();
    }

    /// The picture you have just set is being filmed: the notice about it stays and says so.
    pub(super) fn go_on_with_notice(&mut self, cx: &mut Context<Self>) {
        let told = self.said_moving.notice.take();
        let Some(notice) = self.notice.as_mut().filter(|notice| Some(notice.id) == told) else { return };
        notice.text = format!("{}. It moves on the lock screen in a few minutes", notice.text.trim_end_matches('.')).into();
        self.end_notice_after(6, cx);
    }

    pub(super) fn end_notice_after(&mut self, seconds: u64, cx: &mut Context<Self>) {
        self.notice_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(seconds)).await;
            this.update(cx, |model, cx| {
                model.notice = None;
                model.say_next(cx);
                cx.notify();
            })
            .ok();
        }));
    }
}

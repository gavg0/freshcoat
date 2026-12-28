//! Every key of the Studio, and what the mouse holds while it moves.

use std::rc::Rc;

use freshcoat_kit::{TextBlock, Tray};
use gpui::{App, Context, Global, KeyBinding, KeyBindingContextPredicate, KeyDownEvent, Modifiers, Pixels, Point, Window, actions};
use uuid::Uuid;

use crate::{
    editor::{Hand, Selection, StudioEditor},
    page::StudioPage,
    text_geometry::{Guides, Handle, kept},
};

actions!(freshcoat_studio, [Panels, Finish]);

/// The page while it has the keys itself. No field and no menu.
pub const PAGE: &str = "Studio";
/// The page while something on it has the keys.
pub const AROUND: &str = "StudioAround";
pub const WRITER: &str = "StudioWriter";
const KEEP_TEXT: &str = "freshcoat_field::KeepText";

struct Bound;

impl Global for Bound {}

/// bezel moves the focus with Tab, so it needs bindings of its own. The other keys are heard as they come.
pub fn bind(cx: &mut App) {
    if !cx.has_global::<Bound>() {
        cx.set_global(Bound);
        cx.bind_keys([KeyBinding::new("tab", Panels, Some(PAGE)), KeyBinding::new("tab", Finish, Some(WRITER))]);
        // A field takes what was typed with Tab too, and it does so with an action of its own.
        for field in ["FreshcoatField", "FreshcoatLines"] {
            let context = KeyBindingContextPredicate::parse(&format!("{AROUND} > {field}")).ok().map(Rc::new);
            if let (Some(context), Ok(keep)) = (context, cx.build_action(KEEP_TEXT, None)) {
                cx.bind_keys(KeyBinding::load("tab", keep, Some(context), false, None, cx).ok());
            }
        }
    }
}

pub enum What {
    /// A layer on its way to another row.
    Row {
        id: Uuid,
        start: usize,
        travel: f32,
    },
    /// The words as they were at the press.
    Words(TextBlock),
    Handle(TextBlock, Handle),
    /// Selecting what is written.
    Letters,
}

pub struct Held {
    pub what: What,
    pub from: Point<Pixels>,
    /// It has gone far enough to be more than a click.
    pub is_on: bool,
    /// What was selected at the press, and the tray that was open.
    pub was: (Selection, Tray),
}

impl StudioPage {
    pub(crate) fn hold(&mut self, what: What, from: Point<Pixels>, cx: &mut Context<Self>) {
        let was = (self.editor.read(cx).selection(), self.tray.tray);
        self.held = Some(Held { what, from, is_on: false, was });
        cx.notify();
    }

    pub(crate) fn pull(&mut self, at: Point<Pixels>, keys: Modifiers, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut held) = self.held.take() else { return };
        let way = at - held.from;
        let slack = match held.what {
            What::Row { .. } => 5.0,
            What::Words(_) => 2.0,
            What::Handle(..) | What::Letters => 1.0,
        };
        if !held.is_on && way.magnitude() < slack {
            self.held = Some(held);
            return;
        }
        let begins = !std::mem::replace(&mut held.is_on, true);
        let (x, y) = (f32::from(way.x), f32::from(way.y));
        match &mut held.what {
            What::Row { id, start, travel } => {
                if begins {
                    self.select(Selection::Layer(*id), cx);
                }
                *travel = self.reorder(*id, *start, y, cx);
            }
            What::Words(block) => self.move_words(block, (x, y), keys.platform, window, cx),
            What::Handle(block, handle) => self.resize_words(block, *handle, (x, y), window, cx),
            What::Letters => self.select_letters(at, window, cx),
        }
        self.held = Some(held);
        cx.notify();
    }

    pub(crate) fn let_go(&mut self, cx: &mut Context<Self>) {
        let Some(held) = self.held.take() else { return };
        match held.what {
            What::Row { .. } => self.know_tip("studio/layers", cx),
            What::Words(_) | What::Handle(..) if held.is_on => self.know_tip("studio/words", cx),
            _ => {}
        }
        match held.what {
            What::Row { id, .. } if !held.is_on => self.select(Selection::Layer(id), cx),
            What::Letters => {}
            _ => {
                self.stage.guides = Guides::default();
                self.editor.act(cx, StudioEditor::rest);
            }
        }
        cx.notify();
    }

    pub(crate) fn press(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (key, with) = (event.keystroke.key.as_str(), event.keystroke.modifiers);
        if with.control || with.alt {
            return;
        }
        if with.platform {
            match key {
                "z" if with.shift => self.editor.act(cx, StudioEditor::redo),
                // An Undo that came up since is what somebody means. Older ones aren't reached from here: whoever goes back to an
                // empty picture would go on through the library.
                "z" if self.model.read(cx).notice_undo_at() > self.editor.read(cx).changed_at() => return,
                "z" => {
                    self.editor.act(cx, StudioEditor::undo);
                    self.know_tip("studio/undo", cx);
                }
                "s" if !with.shift => self.keep(cx),
                _ => return,
            }
            return cx.stop_propagation();
        }
        if !self.focus.is_focused(window) {
            return;
        }
        let far = if with.shift { 0.02 } else { 0.0025 };
        match key {
            "backspace" | "delete" => {
                if let Selection::Layer(id) = self.editor.read(cx).selection() {
                    self.editor.act(cx, |editor| editor.delete(id));
                }
            }
            "escape" if self.step_back(cx) => {}
            "left" => self.nudge(-far, 0.0, cx),
            "right" => self.nudge(far, 0.0, cx),
            "up" => self.nudge(0.0, -far, cx),
            "down" => self.nudge(0.0, far, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Escape: out of the last thing you went into. False when there is none, so somebody else can have the key.
    fn step_back(&mut self, cx: &mut Context<Self>) -> bool {
        if self.offer.is_shown() {
            self.offer.show(false);
        } else if !self.panels.is_shown() {
            self.toggle_panels(cx);
        } else if self.stage.writer.is_some() {
            self.stop_writing(cx);
        } else if self.looks_at.is_some() {
            self.looks_at = None;
        } else if self.editor.read(cx).is_text() {
            self.select(Selection::Base, cx);
        } else {
            return false;
        }
        cx.notify();
        true
    }

    fn nudge(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        if self.editor.read(cx).text_on_picture().is_some() {
            let display = self.display(cx).size.size();
            self.editor.act(cx, |editor| {
                editor.change_text(Some("nudge"), |block| {
                    (block.x, block.y) = (block.x + x, block.y + y);
                    *block = kept(block, display);
                })
            });
        }
    }
}

//! The question about shapes and effects that came with somebody else's pictures: what they are, who they are from as far as
//! anybody knows, and what a yes means.

use std::path::PathBuf;

use freshcoat_kit::{Own, OwnFile, Recipe};
use freshcoat_model::WallpaperModel;
use freshcoat_ui::{button, fg, look, poster, sans, scroller, space, text};
use gpui::{Context, Div, ParentElement, Styled, Window, div, px};

use super::{
    ImportSheet,
    covers::{self, tile},
    view::{ROOM, Row},
};

pub(super) struct Question {
    pub shapes: Vec<Asked>,
    /// How many pictures wait for them.
    waiting: usize,
    /// How those looked last is kept.
    is_drawn: bool,
    is_trying: bool,
    problem: Option<String>,
}

#[derive(Clone)]
pub(super) struct Asked {
    own: Own,
    title: String,
    is_effect: bool,
    by: Option<String>,
    came_with: String,
    /// One that is made with it.
    picture: Option<Recipe>,
}

impl Asked {
    fn word(&self) -> &'static str {
        if self.is_effect { "effect" } else { "shape" }
    }

    /// "A shape from Autumn.freshcoat. It says it is by Somebody". `names_file`: nothing else says which one.
    fn line(&self, names_file: bool) -> String {
        let an = if self.is_effect { "An" } else { "A" };
        let from = if self.came_with.is_empty() || !names_file { String::new() } else { format!(" from {}", self.came_with) };
        let by = self.by.as_ref().map_or("It doesn't say who made it".to_owned(), |by| format!("It says it is by {by}"));
        format!("{an} {}{from}. {by}", self.word())
    }
}

impl Question {
    /// None when nothing waits any more.
    pub fn new(shapes: &[Own], model: &WallpaperModel) -> Option<Self> {
        // The first of a collection says the most.
        let covers = model.collections().iter().flat_map(|collection| &collection.pictures).filter_map(|id| model.picture(id));
        let pictures = covers.chain(model.pictures().values());
        let asked = |own: &Own| {
            let waiting = model.waiting_shape(*own)?;
            let about: Option<OwnFile> = waiting.about(own.id());
            Some(Asked {
                own: *own,
                title: about.as_ref().map_or(own.title(), |about| about.title).to_owned(),
                is_effect: about.as_ref().is_some_and(|about| about.is_effect),
                by: about.and_then(|about| about.by),
                came_with: waiting.came_with.clone(),
                picture: pictures.clone().map(|picture| &picture.recipe).find(|recipe| recipe.own().any(|one| one == *own)).cloned(),
            })
        };
        let shapes: Vec<Asked> = shapes.iter().filter_map(asked).collect();
        let waits = |recipe: &Recipe| recipe.own().any(|own| shapes.iter().any(|asked| asked.own == own));
        let waiting: Vec<_> = model.pictures().values().filter(|picture| waits(&picture.recipe)).collect();
        let is_drawn = waiting.iter().all(|picture| model.lack(&picture.recipe).is_none_or(|lack| lack.is_drawn));
        (!shapes.is_empty()).then_some(Self { waiting: waiting.len(), is_drawn, shapes, is_trying: false, problem: None })
    }

    pub fn title(&self) -> String {
        match &self.shapes[..] {
            _ if self.problem.is_some() => "That didn't work".to_owned(),
            [one] => format!("Use {}?", one.title),
            many => format!("Use {} shapes?", many.len()),
        }
    }

    fn means(&self) -> &'static str {
        if let [one] = &self.shapes[..] {
            if one.is_effect {
                return "An effect is a few lines of code that draw on your graphics chip. It can't open files or go online, and Freshcoat \
                        stops it when it takes too long. A bad one can still slow your Mac down for a moment, so only use it when you \
                        trust who it is from.";
            }
            return "A shape is a few lines of code that draw on your graphics chip. It can't open files or go online, and Freshcoat \
                    stops it when it takes too long. A bad one can still slow your Mac down for a moment, so only use it when you \
                    trust who it is from.";
        }
        "Shapes are a few lines of code that draw on your graphics chip. They can't open files or go online, and Freshcoat stops one \
         that takes too long. A bad one can still slow your Mac down for a moment, so only use them when you trust who they are from."
    }

    /// What "Not now" does.
    fn otherwise(&self) -> Option<String> {
        Some(match (self.waiting, self.is_drawn) {
            (0, _) => return None,
            (1, true) => "Not now: the picture stays as it looked where it comes from. You can still say yes later.".into(),
            (many, true) => format!("Not now: the {many} pictures stay as they looked where they come from. You can still say yes later."),
            (1, false) => "Not now: the picture stays, with only its colours to see. You can still say yes later.".into(),
            (many, false) => format!("Not now: the {many} pictures stay, with only their colours to see. You can still say yes later."),
        })
    }
}

impl ImportSheet {
    /// Asks about these as soon as nothing else is asked.
    pub fn ask(&mut self, shapes: Vec<Own>, cx: &mut Context<Self>) {
        self.asks.extend(shapes);
        if self.files.is_empty() && self.question.is_none() && !self.adding && self.reading == 0 {
            self.next(cx);
        }
    }

    pub(super) fn turn_to_question(&mut self, question: Question, cx: &mut Context<Self>) {
        // Whole pages of rows would keep the graphics chip busy for something nobody scrolls to.
        let recipes: Vec<Recipe> = question.shapes.iter().take(24).filter_map(|asked| asked.picture.clone()).collect();
        self.question = Some(question);
        let cache = self.model.read(cx).cache().clone();
        self.show_covers(cx, move |tell| covers::draw_here(&PathBuf::new(), &recipes, &cache, tell));
    }

    pub fn not_now(&mut self, cx: &mut Context<Self>) {
        if self.question.as_ref().is_some_and(|question| !question.is_trying) {
            self.leave(cx);
        }
    }

    pub fn use_them(&mut self, cx: &mut Context<Self>) {
        let Some(question) = self.question.as_mut().filter(|question| !question.is_trying && question.problem.is_none()) else { return };
        question.is_trying = true;
        let shapes: Vec<Own> = question.shapes.iter().map(|asked| asked.own).collect();
        let used = self.model.update(cx, |model, cx| model.use_shapes(&shapes, cx));
        cx.spawn(async move |this, cx| {
            let used = used.await;
            this.update(cx, |own, cx| {
                let Some(question) = &mut own.question else { return };
                question.is_trying = false;
                match used {
                    Ok(()) => own.leave(cx),
                    Err(problem) => question.problem = Some(problem),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// None when nothing is asked.
    pub(super) fn asked(&mut self, window: &Window, _: &Context<Self>) -> Option<Div> {
        let question = self.question.as_ref()?;
        let words = |line: String| sans(text::LABEL).line_height(px(18.0)).text_color(fg().opacity(0.72)).child(line);
        let below = match &question.problem {
            // As high as what stood there, so the card doesn't jump.
            Some(problem) => div().min_h(px(102.0)).child(words(format!("{problem} The pictures stay as they are."))),
            None => div()
                .flex()
                .flex_col()
                .gap(px(space::S))
                .child(words(question.means().to_owned()))
                .children(question.otherwise().map(words)),
        };
        let place = |at| (PathBuf::new(), at, 0);
        let title = question.title();
        if let [one] = &question.shapes[..] {
            let line = one.line(true);
            let cover = tile(&self.covers.seen(&place(0), window), look::TILE_RADIUS).w(px(ROOM)).h(px(ROOM * 10.0 / 16.0));
            let name = div()
                .flex()
                .flex_col()
                .gap(px(space::XXS))
                .child(poster(title, 34.0, 118.0).fit(ROOM))
                .child(sans(text::BODY).line_clamp(2).text_ellipsis().text_color(fg().opacity(0.88)).child(line));
            return Some(div().flex().flex_col().gap(px(space::M)).child(cover).child(name).child(below));
        }
        let rows: Vec<Row> = question
            .shapes
            .clone()
            .into_iter()
            .enumerate()
            .map(|(at, one)| Row {
                cover: self.covers.seen(&place(at), window),
                name: one.title.clone(),
                line: one.line(false),
                ..Row::default()
            })
            .collect();
        let count = rows.len();
        let list = scroller("shapes").items(count, move |i| rows[i].draw()).gap(space::S).max_h(px(250.0));
        Some(div().flex().flex_col().gap(px(space::M)).child(poster(title, 26.0, 118.0)).child(list).child(below))
    }

    pub(super) fn answers(&self, cx: &mut Context<Self>) -> Div {
        let (is_trying, is_over) = self.question.as_ref().map_or((false, true), |one| (one.is_trying, one.problem.is_some()));
        let many = self.question.as_ref().is_some_and(|one| one.shapes.len() > 1);
        let no = button("shape-no", if is_over { "Close" } else { "Not now" }).disabled(is_trying);
        let no = no.on_click(cx.listener(|own, _, _, cx| own.not_now(cx)));
        let el = div().flex().justify_end().gap(px(space::XS)).child(no);
        if is_over {
            return el;
        }
        let words = match (is_trying, many) {
            (true, _) => "Trying…",
            (false, true) => "Use them",
            (false, false) => "Use it",
        };
        el.child(button("shape-yes", words).main().disabled(is_trying).on_click(cx.listener(|own, _, _, cx| own.use_them(cx))))
    }
}

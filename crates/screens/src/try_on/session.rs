//! One look at pictures on the real desktop: which one is up, and what happens to it. No windows in here.

use std::{collections::BTreeSet, time::Duration};

use freshcoat_kit::{Mode, PictureID, Recipe, Showing, WallpaperCollection};
use freshcoat_model::{TryThis, WallpaperModel};
use freshcoat_render::PictureCache;
use gpui::{Context, Entity, EventEmitter, SharedString, Task};

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub name: String,
    pub recipe: Recipe,
    /// None while it isn't in the library.
    pub picture: Option<PictureID>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    PutBack,
    Kept,
    /// Something else was set or tried on meanwhile. That stays.
    Overtaken,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Progress {
    Drawing,
    Up,
    Failed(SharedString),
}

const RENEWS: Duration = Duration::from_secs(60);
/// A picture that isn't up by then won't come.
const LATE: Duration = Duration::from_secs(8);
const NOTHING_CHANGED: &str = "The desktop didn't change. Put it back and try again.";

pub struct TryOnSession {
    model: Entity<WallpaperModel>,
    /// Where the panel is.
    display: String,
    /// "Slow Halo", none when Freshcoat hasn't set anything.
    before: Option<String>,
    /// "both displays"
    place: String,
    looks: Vec<Look>,
    index: usize,
    is_choosing: bool,
    choice: usize,
    added: Option<SharedString>,
    end: Option<End>,
    is_late: bool,
    /// What the desktop was asked for last.
    asked: Option<Recipe>,
    settle: Duration,
    showing: Option<Task<()>>,
    renewing: Option<Task<()>>,
    forgetting: Option<Task<()>>,
}

impl EventEmitter<End> for TryOnSession {}

impl TryOnSession {
    pub fn new(this: TryThis, model: Entity<WallpaperModel>, display: Option<String>, cx: &mut Context<Self>) -> Self {
        let own = model.read(cx);
        let mut all = this.others;
        let start = all.iter().position(|(_, recipe)| *recipe == this.recipe).unwrap_or_else(|| {
            all.insert(0, (this.name.clone(), this.recipe.clone()));
            0
        });
        let look = |(name, recipe): (String, Recipe)| Look { picture: own.picture_like(&recipe).map(|like| like.id.clone()), name, recipe };
        let mut looks: Vec<Look> = all.into_iter().map(look).collect();
        looks[start].name = this.name;
        looks[start].picture = this.picture.or(looks[start].picture.take());
        let titles: BTreeSet<&str> =
            own.displays().iter().filter_map(|display| own.title_of(&own.running(Some(&display.id))?.showing)).collect();
        let before = match titles.len() {
            0 | 1 => titles.first().map(|title| (*title).to_owned()),
            _ => Some("the old ones".to_owned()),
        };
        let display = display.unwrap_or_else(|| own.main_display().id);
        let place = place(own);
        cx.observe(&model, |this, _, cx| {
            this.look_around(cx);
            cx.notify();
        })
        .detach();
        Self {
            display,
            before,
            place,
            looks,
            index: start,
            is_choosing: false,
            choice: 0,
            added: None,
            end: None,
            is_late: false,
            asked: None,
            settle: Duration::from_millis(120),
            showing: None,
            renewing: None,
            forgetting: None,
            model,
        }
    }

    /// Shows it and keeps it alive while you look.
    pub fn begin(&mut self, cx: &mut Context<Self>) {
        self.show(cx);
        self.renewing = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(RENEWS).await;
                let goes_on = this.update(cx, |this, cx| {
                    // This Mac stood still for longer than a try-on lasts, and the old picture is back already.
                    if this.is_over(cx) {
                        this.put_back(cx);
                    } else if this.end.is_none() {
                        this.model.update(cx, |model, cx| model.renew_try_on(cx));
                    }
                    this.end.is_none()
                });
                if !goes_on.unwrap_or(false) {
                    return;
                }
            }
        }));
    }

    fn is_over(&self, cx: &Context<Self>) -> bool {
        self.model.read(cx).state().try_on.as_ref().is_some_and(|try_on| try_on.until < freshcoat_kit::now())
    }

    /// Something was set, or the display went away: the end came from outside.
    fn look_around(&mut self, cx: &mut Context<Self>) {
        if self.end.is_some() || self.asked.is_none() {
            return;
        }
        let model = self.model.read(cx);
        let is_ours = model.state().try_on.as_ref().is_some_and(|try_on| Some(&try_on.recipe) == self.asked.as_ref());
        let is_here = model.displays().iter().any(|display| display.id == self.display);
        if !is_ours {
            self.finish(End::Overtaken, cx);
        } else if !is_here {
            self.put_back(cx);
        }
    }

    // What there is to show ---------------------------------------------------------------------------------------------

    pub fn model(&self) -> &Entity<WallpaperModel> {
        &self.model
    }
    pub fn display(&self) -> &str {
        &self.display
    }
    pub fn before(&self) -> Option<&str> {
        self.before.as_deref()
    }
    pub fn looks(&self) -> &[Look] {
        &self.looks
    }
    pub fn index(&self) -> usize {
        self.index
    }
    pub fn look(&self) -> &Look {
        &self.looks[self.index]
    }
    /// The strip shows collections to add the picture to.
    pub fn is_choosing(&self) -> bool {
        self.is_choosing
    }
    /// The collection under the arrow keys. Past the last one is "New collection".
    pub fn choice(&self) -> usize {
        self.choice
    }
    /// "Added to Posters", until you go on.
    pub fn added(&self) -> Option<&SharedString> {
        self.added.as_ref()
    }
    pub fn end(&self) -> Option<End> {
        self.end
    }

    pub fn is_in(&self, collection: &WallpaperCollection) -> bool {
        self.look().picture.as_ref().is_some_and(|picture| collection.pictures.contains(picture))
    }

    /// Whether the picture has reached the display the panel is on.
    pub fn progress(&self, model: &WallpaperModel) -> Progress {
        let waits = if self.is_late { Progress::Failed(NOTHING_CHANGED.into()) } else { Progress::Drawing };
        let status = model.status().and_then(|status| status.displays.get(&self.display));
        let (Some(status), Some(display)) = (status, model.displays().iter().find(|display| display.id == self.display)) else {
            return waits;
        };
        if let Some(problem) = &status.problem {
            return Progress::Failed(problem.clone().into());
        }
        let name = format!("{}.heic", PictureCache::key(&self.look().recipe, display.size));
        if status.file.as_ref().is_some_and(|file| file.ends_with(&name)) { Progress::Up } else { waits }
    }

    /// Under the name.
    pub fn line(&self, model: &WallpaperModel) -> (bool, SharedString) {
        if self.is_choosing {
            // Freshcoat's window is away, so its notice isn't seen: why the picture didn't get into the last one.
            let problem = model.notice().filter(|notice| notice.is_problem);
            return problem.map_or_else(|| (false, "pick a collection for it".into()), |problem| (true, problem.text.clone()));
        }
        match self.progress(model) {
            Progress::Failed(problem) => (true, problem),
            Progress::Drawing => (false, format!("drawing it for {}", self.place).into()),
            Progress::Up => (false, format!("on {} while you look", self.place).into()),
        }
    }

    // Flipping ----------------------------------------------------------------------------------------------------------

    pub fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        if self.end.is_some() {
            return;
        }
        if self.is_choosing {
            let last = self.model.read(cx).collections().len();
            self.choice = self.choice.saturating_add_signed(by).min(last);
            cx.notify();
        } else if let Some(next) = self.index.checked_add_signed(by) {
            self.go(next, cx);
        }
    }

    pub fn go(&mut self, next: usize, cx: &mut Context<Self>) {
        if next >= self.looks.len() || next == self.index || self.end.is_some() {
            return;
        }
        (self.index, self.added, self.is_late) = (next, None, false);
        let settle = self.settle;
        // Flipping fast only shows where you stop.
        self.showing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(settle).await;
            this.update(cx, |this, cx| this.show(cx)).ok();
        }));
        cx.notify();
    }

    fn show(&mut self, cx: &mut Context<Self>) {
        if self.end.is_some() {
            return;
        }
        let recipe = self.look().recipe.clone();
        self.asked = Some(recipe.clone());
        self.is_late = false;
        self.model.update(cx, |model, cx| model.try_on(&recipe, None, cx));
        self.forgetting = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(LATE).await;
            this.update(cx, |this, cx| {
                this.is_late = this.progress(this.model.read(cx)) == Progress::Drawing;
                cx.notify();
            })
            .ok();
        }));
    }

    // Ends --------------------------------------------------------------------------------------------------------------

    pub fn put_back(&mut self, cx: &mut Context<Self>) {
        if self.end.is_none() {
            self.finish(End::PutBack, cx);
            self.model.update(cx, |model, cx| model.end_try_on(cx));
        }
    }

    /// Escape: out of the collections first, then out of the try-on.
    pub fn escape(&mut self, cx: &mut Context<Self>) {
        if self.is_choosing {
            self.is_choosing = false;
            cx.notify();
        } else {
            self.put_back(cx);
        }
    }

    /// It is wallpaper from now on, where it was tried on, and in the library.
    pub fn leave_it_on(&mut self, cx: &mut Context<Self>) {
        if self.end.is_some() {
            return;
        }
        let picture = self.kept(cx);
        let is_set = self.model.update(cx, |model, cx| {
            let on = model.state().try_on.as_ref().and_then(|tried| tried.display.clone());
            let is_set = model.put_on(Showing::Picture(picture), on.as_deref(), cx);
            if !is_set {
                model.end_try_on(cx);
            }
            is_set
        });
        self.finish(if is_set { End::Kept } else { End::PutBack }, cx);
    }

    /// Another try-on takes its place.
    pub(super) fn overtake(&mut self, cx: &mut Context<Self>) {
        if self.end.is_none() {
            self.finish(End::Overtaken, cx);
        }
    }

    fn finish(&mut self, how: End, cx: &mut Context<Self>) {
        (self.showing, self.renewing, self.forgetting) = (None, None, None);
        self.end = Some(how);
        cx.emit(how);
        cx.notify();
    }

    /// The picture's id, kept in the library first when it is new.
    fn kept(&mut self, cx: &mut Context<Self>) -> PictureID {
        let look = self.look().clone();
        if let Some(id) = look.picture.filter(|id| self.model.read(cx).picture(id).is_some()) {
            return id;
        }
        let picture = self.model.update(cx, |model, cx| model.keep(&look.recipe, Some(&look.name), None, cx));
        let look = &mut self.looks[self.index];
        (look.name, look.picture) = (picture.name, Some(picture.id.clone()));
        picture.id
    }

    // Collections -------------------------------------------------------------------------------------------------------

    pub fn choose(&mut self, cx: &mut Context<Self>) {
        if self.end.is_none() {
            (self.added, self.choice, self.is_choosing) = (None, 0, true);
            cx.notify();
        }
    }

    /// Return: adds to the chosen collection, or leaves the picture on.
    pub fn confirm(&mut self, cx: &mut Context<Self>) {
        if !self.is_choosing {
            return self.leave_it_on(cx);
        }
        let chosen = self.model.read(cx).collections().get(self.choice).map(|collection| collection.id.clone());
        self.add(chosen.as_deref(), cx);
    }

    /// None makes a new collection. When it couldn't be saved you go on choosing.
    pub fn add(&mut self, collection: Option<&str>, cx: &mut Context<Self>) {
        if self.end.is_some() {
            return;
        }
        let picture = self.kept(cx);
        let name = self.model.update(cx, |model, cx| {
            model.picture(&picture)?;
            let id = match collection {
                Some(id) => model.add(&[picture], id, None, cx).then(|| id.to_owned())?,
                None => model.new_collection("New collection", vec![picture], Mode::default(), cx).id,
            };
            model.collection(&id).map(|collection| collection.name.clone())
        });
        self.is_choosing = name.is_none();
        self.added = name.map(|name| format!("Added to {name}").into());
        cx.notify();
    }
}

/// The displays it can be seen on. The ones that couldn't be put back keep what they show.
fn place(model: &WallpaperModel) -> String {
    let displays = model.displays();
    let reached: Vec<_> = displays.iter().filter(|display| model.try_on_problem(Some(&display.id)).is_none()).collect();
    match (reached.as_slice(), displays.len()) {
        (_, 0 | 1) | ([], _) => "your desktop".into(),
        ([one], _) => one.name.clone(),
        ([_, _], 2) => "both displays".into(),
        (some, all) if some.len() == all => format!("all {all} displays"),
        (some, _) => format!("{} displays", some.len()),
    }
}

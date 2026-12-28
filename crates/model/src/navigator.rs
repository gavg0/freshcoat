use freshcoat_kit::{CollectionID, PictureID, Recipe, Rect};
use gpui::{App, Context, SharedString};

use crate::WallpaperModel;

/// The pages.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Route {
    Home,
    Collection(CollectionID),
    /// What is on, your collections, your pictures and your displays: one page.
    Library(Section),
    Shuffle,
    /// The Shuffle wall for `WallpaperModel::photo_in_hand`.
    Photo,
    /// The Studio for `WallpaperModel::draft`; a fresh picture when there is none.
    Studio,
    /// New pictures in a style, for a collection.
    Styles(Like),
    Settings,
}

/// What the new pictures take after.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Like {
    /// A style is picked first.
    #[default]
    Nothing,
    /// "More in this style": they go into it too.
    Collection(CollectionID),
    /// "More like this"
    Picture(PictureID),
}

/// The part of the Library that is asked for. It is the same page for all of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Section {
    #[default]
    Top,
    Collections,
    Pictures,
    /// Pictures, and only photos.
    Photos,
    Screens,
}

impl Like {
    /// None: only photos, or shapes that aren't here, and nothing takes after those.
    pub fn picture(id: &str, model: &WallpaperModel) -> Option<Self> {
        model.picture(id).filter(|picture| has_look(&picture.recipe)).map(|picture| Self::Picture(picture.id.clone()))
    }

    pub fn collection(id: &str, model: &WallpaperModel) -> Option<Self> {
        let own = model.collection(id)?;
        let mut all = own.pictures.iter().filter_map(|id| model.picture(id));
        all.any(|picture| has_look(&picture.recipe)).then(|| Self::Collection(own.id.clone()))
    }
}

fn has_look(recipe: &Recipe) -> bool {
    recipe.shape().is_some() && recipe.missing().is_none()
}

impl Route {
    pub const LIBRARY: Self = Self::Library(Section::Top);

    pub fn is_library(&self) -> bool {
        matches!(self, Self::Library(_))
    }

    pub fn key(&self) -> String {
        match self {
            Self::Collection(id) => return format!("collection/{id}"),
            Self::Styles(Like::Collection(id)) => return format!("styles/collection/{id}"),
            Self::Styles(Like::Picture(id)) => return format!("styles/picture/{id}"),
            Self::Styles(Like::Nothing) => "styles",
            Self::Home => "home",
            Self::Library(Section::Top) => "library",
            Self::Library(Section::Collections) => "collections",
            Self::Library(Section::Pictures) => "pictures",
            Self::Library(Section::Photos) => "photos",
            Self::Library(Section::Screens) => "screens",
            Self::Shuffle => "shuffle",
            Self::Photo => "photo",
            Self::Studio => "studio",
            Self::Settings => "settings",
        }
        .to_owned()
    }

    pub fn from_key(key: &str) -> Option<Self> {
        if let Some(id) = key.strip_prefix("collection/").filter(|id| !id.is_empty()) {
            return Some(Self::Collection(id.to_owned()));
        }
        if let Some((what, id)) = key.strip_prefix("styles/").and_then(|key| key.split_once('/')).filter(|(_, id)| !id.is_empty()) {
            return match what {
                "collection" => Some(Self::Styles(Like::Collection(id.to_owned()))),
                "picture" => Some(Self::Styles(Like::Picture(id.to_owned()))),
                _ => None,
            };
        }
        let sections = [Section::Top, Section::Collections, Section::Pictures, Section::Photos, Section::Screens].map(Self::Library);
        let pages = [Self::Home, Self::Shuffle, Self::Photo, Self::Studio, Self::Styles(Like::Nothing), Self::Settings];
        pages.into_iter().chain(sections).find(|route| route.key() == key)
    }

    /// What the back button of the page on top of this one says.
    pub fn title(&self, model: &WallpaperModel) -> SharedString {
        match self {
            Self::Collection(id) => model.collection(id).map_or("Collection".into(), |collection| collection.name.clone().into()),
            Self::Home => "Home".into(),
            Self::Library(_) => "Library".into(),
            Self::Shuffle => "Shuffle".into(),
            Self::Photo => model.photo_in_hand.as_ref().map_or("Photo".into(), |photo| photo.name.clone().into()),
            Self::Studio => "Studio".into(),
            Self::Styles(_) => "New pictures".into(),
            Self::Settings => "Settings".into(),
        }
    }
}

/// An open page. Its `id` stays while it is open, so the window can keep the page's view by it.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub id: u64,
    pub route: Route,
    /// It opens out of this and closes back into it.
    pub out_of: Option<Origin>,
    /// The picture it came with is on it now, so the one that grew may go.
    pub has_picture: bool,
    /// Somebody went on inside the page: `back` first goes back to where it began, which is called this.
    pub inside: Option<SharedString>,
}

/// A picture on the page below: a tile, or a tool of Home.
#[derive(Clone, Debug, PartialEq)]
pub struct Origin {
    /// In the window.
    pub place: Rect,
    pub radius: f32,
    pub recipe: Recipe,
}

/// Where you are. The first page is always Home; the one on top is shown.
pub struct Navigator {
    pages: Vec<Page>,
    next: u64,
    /// Counts up whenever somebody asks for a page, also for the one that is shown: the Library goes to that section again.
    asked: u64,
    /// Settings begins at its part about agents.
    to_agents: bool,
}

impl Default for Navigator {
    fn default() -> Self {
        Self {
            pages: vec![Page { id: 0, route: Route::Home, out_of: None, has_picture: true, inside: None }],
            next: 1,
            asked: 0,
            to_agents: false,
        }
    }
}

impl Navigator {
    pub fn new(_: &mut Context<Self>) -> Self {
        Self::default()
    }

    /// Every open page, the shown one last.
    pub fn pages(&self) -> &[Page] {
        &self.pages
    }

    pub fn current(&self) -> &Route {
        self.pages.last().map_or(&Route::Home, |page| &page.route)
    }

    /// The page `back` returns to. None on Home.
    pub fn before(&self) -> Option<&Route> {
        self.pages.iter().rev().nth(1).map(|page| &page.route)
    }

    pub fn open(&mut self, route: Route, cx: &mut Context<Self>) {
        self.open_out_of(route, None, cx);
    }

    /// The page grows out of a picture of this one.
    pub fn open_out_of(&mut self, route: Route, out_of: Option<Origin>, cx: &mut Context<Self>) {
        self.asked += 1;
        match self.pages.last_mut() {
            Some(page) if page.route.is_library() && route.is_library() => page.route = route,
            Some(page) if page.route == route => return,
            _ if route == Route::Home => self.pages.truncate(1),
            _ => self.push(route, out_of),
        }
        cx.notify();
    }

    /// Settings, where an agent is let in.
    pub fn open_agents(&mut self, cx: &mut Context<Self>) {
        self.to_agents = true;
        self.open(Route::Settings, cx);
    }

    /// Once: whether the page goes there.
    pub fn take_to_agents(&mut self) -> bool {
        std::mem::take(&mut self.to_agents)
    }

    pub fn asked(&self) -> u64 {
        self.asked
    }

    /// The shown page went on inside itself. It goes back when `is_inside` no longer says so.
    pub fn go_inside(&mut self, from: impl Into<SharedString>, cx: &mut Context<Self>) {
        if let Some(page) = self.pages.last_mut().filter(|page| page.inside.is_none()) {
            page.inside = Some(from.into());
            cx.notify();
        }
    }

    pub fn is_inside(&self, page: u64) -> bool {
        self.pages.iter().any(|own| own.id == page && own.inside.is_some())
    }

    pub fn back(&mut self, cx: &mut Context<Self>) {
        if self.pages.last_mut().is_some_and(|page| page.inside.take().is_some()) {
            return cx.notify();
        }
        if self.pages.len() > 1 {
            self.pages.pop();
            cx.notify();
        }
    }

    /// The shown page says that its own picture is there.
    pub fn picture_is_there(&mut self, cx: &mut Context<Self>) {
        if let Some(page) = self.pages.last_mut().filter(|page| !page.has_picture) {
            page.has_picture = true;
            cx.notify();
        }
    }

    /// Opens a page in place of the shown one: a new picture's Studio becomes that picture's page.
    pub fn replace_top(&mut self, route: Route, cx: &mut Context<Self>) {
        if self.pages.len() > 1 {
            self.pages.pop();
        }
        if *self.current() != route {
            self.push(route, None);
        }
        cx.notify();
    }

    /// The shown page stays and stands for another route.
    pub fn turn_to(&mut self, route: Route, cx: &mut Context<Self>) {
        if let Some(page) = self.pages.last_mut().filter(|page| page.route != route) {
            page.route = route;
            cx.notify();
        }
    }

    /// Closes the pages of a collection that is gone, wherever they are.
    pub fn close(&mut self, route: &Route, cx: &mut Context<Self>) {
        let before = self.pages.len();
        self.pages.retain(|page| page.id == 0 || page.route != *route);
        if self.pages.len() != before {
            cx.notify();
        }
    }

    /// The gear and cmd-comma: opens Settings on top of whatever is showing, or closes it.
    pub fn toggle_settings(&mut self, cx: &mut Context<Self>) {
        if *self.current() == Route::Settings { self.back(cx) } else { self.open(Route::Settings, cx) }
    }

    fn push(&mut self, route: Route, out_of: Option<Origin>) {
        self.pages.push(Page { id: self.next, route, out_of, has_picture: false, inside: None });
        self.next += 1;
    }

    /// The words in the back button.
    pub fn back_title(&self, model: &gpui::Entity<WallpaperModel>, cx: &App) -> Option<SharedString> {
        let inside = self.pages.last().and_then(|page| page.inside.clone());
        inside.or_else(|| self.before().map(|route| route.title(model.read(cx))))
    }
}

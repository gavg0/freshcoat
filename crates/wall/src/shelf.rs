//! What hangs on a wall: every collection and every picture with what is said about it, and the filters.

use std::{
    collections::{BTreeSet, HashMap},
    rc::Rc,
};

use freshcoat_kit::{Mode, Picture, PictureID, PictureKind, PictureSlot, Showing, WallpaperCollection};
use freshcoat_model::{Lack, WallpaperModel, members};
use freshcoat_render::{Hues, MacAccent};

use crate::text::Words;

/// One thing on a wall.
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    Collection(Rc<Cover>),
    Picture(Rc<Item>),
}

impl Piece {
    pub fn showing(&self) -> Showing {
        match self {
            Self::Collection(cover) => Showing::Collection(cover.collection.id.clone()),
            Self::Picture(item) => Showing::Picture(item.picture.id.clone()),
        }
    }
}

/// A collection.
#[derive(Clone, Debug, PartialEq)]
pub struct Cover {
    /// Without the pictures that don't exist any more.
    pub collection: WallpaperCollection,
    /// What it shows now, or would show, and up to five that come after it. With the sun its six lights, the one of now first.
    pub slots: Vec<PictureSlot>,
    /// "On now", or the display it is on.
    pub on: Option<String>,
    /// Made or saved here, not one that Freshcoat brought.
    pub is_own: bool,
    pub has_dark: bool,
    /// Those of its pictures whose photo isn't on this Mac.
    pub missing: Vec<PictureID>,
    /// How many of its pictures have which colour, for the filter.
    pub(crate) hues: Vec<Option<Hues>>,
}

impl Cover {
    /// The most pictures one shows: a large one and a strip of five.
    pub const MOST: usize = 6;

    fn new(stored: &WallpaperCollection, model: &WallpaperModel) -> Self {
        let collection = model.usable(stored);
        let now = model.slot_now(stored).filter(|slot| model.picture(&slot.picture).is_some());
        let mut slots = match collection.mode {
            Mode::Sun => model.strip(&collection),
            _ => collection.pictures.iter().cloned().map(PictureSlot::new).collect(),
        };
        if let Some(at) = now.as_ref().and_then(|now| slots.iter().position(|slot| slot == now)) {
            slots.rotate_left(at);
        } else if let Some(now) = now {
            slots.insert(0, now);
        }
        slots.truncate(Self::MOST);
        let showing = Showing::Collection(stored.id.clone());
        let hues = members(&collection).collect::<BTreeSet<_>>().into_iter().map(|id| model.hues(&PictureSlot::new(id.clone())));
        Self {
            on: Words::on_now(&showing, model.state(), model.displays()),
            is_own: is_own(&stored.id),
            has_dark: model.has_dark_ones(stored),
            missing: slots.iter().map(|slot| slot.picture.clone()).filter(|id| is_missing(id, model)).collect(),
            hues: hues.collect(),
            slots,
            collection,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// A third of its pictures is enough, or the one it shows.
    fn has(&self, hue: MacAccent) -> bool {
        let with = self.hues.iter().filter(|hues| hues.is_some_and(|hues| hues.has(hue))).count();
        with > 0 && with * 3 >= self.hues.len()
    }
}

fn is_missing(id: &str, model: &WallpaperModel) -> bool {
    model.picture(id).is_some_and(|picture| model.is_missing(&picture.recipe))
}

/// A picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub picture: Picture,
    /// The names of its collections, oldest first.
    pub homes: Vec<String>,
    /// None: not measured yet.
    pub is_dark: Option<bool>,
    pub hues: Option<Hues>,
    /// It is on by itself, not as part of a collection.
    pub on: Option<String>,
    pub is_own: bool,
    /// Its photo isn't on this Mac any more.
    pub is_missing: bool,
    /// What it says when its shape or an effect isn't here.
    pub lack: Option<String>,
}

impl Item {
    pub fn id(&self) -> &PictureID {
        &self.picture.id
    }
}

/// The pictures and collections that come with the app have ids of their own.
pub fn is_own(id: &str) -> bool {
    !id.starts_with("starter-")
}

/// The whole library in the order of the walls: what is on, their own from the newest on, then what Freshcoat brought.
#[derive(Default)]
pub struct Shelf {
    pub covers: Vec<Rc<Cover>>,
    pub items: Vec<Rc<Item>>,
    /// Whether every picture is measured. Before that a colour or a count would leave some out.
    pub is_measured: bool,
}

impl Shelf {
    pub fn of(model: &WallpaperModel) -> Self {
        let covers = model.collections_in_order().into_iter().map(|collection| Rc::new(Cover::new(collection, model))).collect();

        let mut homes: HashMap<&PictureID, Vec<&str>> = HashMap::new();
        // Freshcoat's all came at once. One of every collection, then the next of every collection, so no two neighbours look
        // alike. From the last picture on and half way round, because a collection beside them shows its first ones already.
        let mut places: HashMap<&PictureID, (usize, usize)> = HashMap::new();
        let count = model.collections().len();
        for (index, collection) in model.collections().iter().enumerate() {
            for id in members(collection).collect::<BTreeSet<_>>() {
                homes.entry(id).or_default().push(&collection.name);
            }
            for (at, id) in collection.pictures.iter().enumerate() {
                places.entry(id).or_insert((collection.pictures.len() - at, (index + count / 2) % count));
            }
        }
        let item = |picture: &Picture| {
            let slot = PictureSlot::new(picture.id.clone());
            Rc::new(Item {
                homes: homes.get(&picture.id).into_iter().flatten().map(|name| (*name).to_owned()).collect(),
                is_dark: model.slot_is_dark(&slot),
                hues: model.hues(&slot),
                on: Words::on_now(&Showing::Picture(picture.id.clone()), model.state(), model.displays()),
                is_own: is_own(&picture.id),
                is_missing: model.is_missing(&picture.recipe),
                lack: model.lack(&picture.recipe).map(Lack::words),
                picture: picture.clone(),
            })
        };
        let mut items: Vec<_> = model.pictures().values().map(item).collect();
        items.sort_by_cached_key(|item| {
            let picture = &item.picture;
            let place = if item.is_own { (0, 0) } else { places.get(&picture.id).copied().unwrap_or((usize::MAX, 0)) };
            (item.on.is_none(), !item.is_own, place, -picture.created_at.as_nanosecond(), picture.name.clone(), picture.id.clone())
        });
        Self { covers, items, is_measured: model.is_library_measured() }
    }

    pub fn covers(&self, filter: &Filter) -> Vec<Rc<Cover>> {
        self.covers.iter().filter(|cover| filter.fits_cover(cover)).cloned().collect()
    }

    pub fn items(&self, filter: &Filter) -> Vec<Rc<Item>> {
        self.items.iter().filter(|item| filter.fits(item)).cloned().collect()
    }

    pub fn is_empty(&self) -> bool {
        self.covers.is_empty() && self.items.is_empty()
    }

    /// How many pictures there would be with one part of the filter changed.
    pub fn count(&self, filter: &Filter, change: impl FnOnce(&mut Filter)) -> usize {
        let mut copy = filter.clone();
        change(&mut copy);
        self.items.iter().filter(|item| copy.fits(item)).count()
    }

    /// The kinds to choose from. With only one kind there is nothing to choose.
    pub fn kinds(&self, filter: &Filter) -> Vec<PictureKind> {
        let has = |kind: &PictureKind| filter.kind == Some(*kind) || self.items.iter().any(|item| item.picture.kind() == *kind);
        let there: Vec<_> = PictureKind::ALL.into_iter().filter(has).collect();
        if there.len() > 1 || filter.kind.is_some() { there } else { Vec::new() }
    }

    /// Whether Dark and Bright are worth a choice: the library has both.
    pub fn has_tones(&self, filter: &Filter) -> bool {
        let has = |dark: bool| self.items.iter().any(|item| item.is_dark == Some(dark));
        filter.is_dark.is_some() || (has(true) && has(false))
    }

    pub fn has_loose(&self, filter: &Filter) -> bool {
        filter.is_loose || self.items.iter().any(|item| item.homes.is_empty())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Only {
    #[default]
    Everything,
    Collections,
    Pictures,
}

impl Only {
    pub const ALL: [Self; 3] = [Self::Everything, Self::Collections, Self::Pictures];

    pub fn title(self) -> &'static str {
        match self {
            Self::Everything => "Everything",
            Self::Collections => "Collections",
            Self::Pictures => "Pictures",
        }
    }
}

/// What a wall shows. Everything that is set has to fit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    pub only: Only,
    pub hue: Option<MacAccent>,
    pub kind: Option<PictureKind>,
    pub is_dark: Option<bool>,
    /// Only pictures in no collection.
    pub is_loose: bool,
}

/// The colours in the order of `freshcoat_ui::theme::hues`.
pub const HUES: [MacAccent; 8] = [
    MacAccent::Red,
    MacAccent::Orange,
    MacAccent::Yellow,
    MacAccent::Green,
    MacAccent::Blue,
    MacAccent::Purple,
    MacAccent::Pink,
    MacAccent::Graphite,
];

/// "Green", and for the last one what it really is.
pub fn hue_title(hue: MacAccent) -> &'static str {
    if hue == MacAccent::Graphite { "White, grey and black" } else { hue.title() }
}

impl Filter {
    pub fn is_on(&self) -> bool {
        *self != Self::default()
    }

    pub fn fits(&self, item: &Item) -> bool {
        self.only != Only::Collections
            && self.hue.is_none_or(|hue| item.hues.is_some_and(|hues| hues.has(hue)))
            && self.kind.is_none_or(|kind| item.picture.kind() == kind)
            && self.is_dark.is_none_or(|dark| item.is_dark == Some(dark))
            && (!self.is_loose || item.homes.is_empty())
    }

    /// A collection has a colour, but it is neither dark nor a photo.
    pub fn fits_cover(&self, cover: &Cover) -> bool {
        self.only != Only::Pictures && self.hue.is_none_or(|hue| cover.has(hue))
    }

    /// "There is no dark picture from macOS that is in no collection."
    pub fn nothing(&self) -> String {
        let hue = match self.hue {
            Some(MacAccent::Graphite) => "white, grey or black ".to_owned(),
            Some(hue) => format!("{} ", hue.title().to_lowercase()),
            None => String::new(),
        };
        let tone = self.is_dark.map_or("", |dark| if dark { "dark " } else { "bright " });
        let (what, origin) = match (self.only, self.kind) {
            (Only::Collections, _) => ("collection", ""),
            (_, Some(PictureKind::Drawn)) => ("picture", " made by Freshcoat"),
            (_, Some(PictureKind::Mac)) => ("picture", " from macOS"),
            (_, Some(PictureKind::Photo)) => ("photo", " of your own"),
            (_, None) => ("picture", ""),
        };
        let loose = if self.is_loose { " that is in no collection" } else { "" };
        format!("There is no {tone}{hue}{what}{origin}{loose}.")
    }
}

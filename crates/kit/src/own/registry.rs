//! Which shapes and effects from files there are right now, for everybody in this process.

use std::{
    collections::{HashMap, HashSet},
    fmt,
    sync::{Arc, LazyLock, PoisonError, RwLock},
};

use super::{OwnFile, head::Slider};
use crate::{catalog::Param, plain::seen};

/// A shape or an effect from a file, by the name of the file. It stays the same one when the file changes or goes away.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Own(&'static str);

impl fmt::Debug for Own {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Own({})", self.0)
    }
}

#[derive(Default)]
struct Registry {
    files: HashMap<Own, Arc<OwnFile>>,
    /// What recipes call those that aren't here.
    titles: HashMap<Own, &'static str>,
    /// The stamps of those that were here once.
    gone: HashMap<Own, u64>,
    /// What `LOOK` is right now.
    look: Option<Arc<OwnFile>>,
    /// Those who want to know when one is put aside, for as long as they answer true.
    told: Vec<Told>,
}

type Told = Box<dyn Fn(Own) -> bool + Send + Sync>;

impl Registry {
    fn file(&self, own: Own) -> Option<&Arc<OwnFile>> {
        if own == Own::LOOK { self.look.as_ref() } else { self.files.get(&own) }
    }
}

static REGISTRY: LazyLock<RwLock<Registry>> = LazyLock::new(RwLock::default);

fn read<T>(of: impl FnOnce(&Registry) -> T) -> T {
    of(&REGISTRY.read().unwrap_or_else(PoisonError::into_inner))
}

fn write<T>(of: impl FnOnce(&mut Registry) -> T) -> T {
    of(&mut REGISTRY.write().unwrap_or_else(PoisonError::into_inner))
}

impl Own {
    pub const LONGEST: usize = 60;
    /// What stands before the id where shapes and effects are named by one word.
    pub const MARK: &'static str = "own:";
    /// One that is only looked at and belongs to nobody. No file can have this name, and no list has it.
    pub const LOOK: Self = Self("/look");

    /// None for what can't be the name of a file here.
    pub fn checked(id: &str) -> Option<Self> {
        let is_plain = |c: char| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.' | '(' | ')' | '\'' | '+' | '&');
        let is_id =
            !id.is_empty() && id.len() <= Self::LONGEST && !id.starts_with(['.', ' ']) && !id.ends_with(' ') && id.chars().all(is_plain);
        is_id.then(|| Self(held(id)))
    }

    /// "Night Rain" → "night-rain".
    pub fn id_for(title: &str) -> String {
        let letters = title.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { ' ' }).collect::<String>();
        let id = letters.split_whitespace().collect::<Vec<_>>().join("-");
        let id: String = id.chars().take(Self::LONGEST - 4).collect();
        if id.is_empty() { "shape".into() } else { id.trim_end_matches('-').to_owned() }
    }

    pub fn id(self) -> &'static str {
        self.0
    }

    /// "own:night-rain", for a file that names shapes by one word.
    pub fn word(self) -> &'static str {
        held(&format!("{}{}", Self::MARK, self.0))
    }

    pub fn file(self) -> Option<Arc<OwnFile>> {
        read(|registry| registry.file(self).cloned())
    }

    pub fn is_here(self) -> bool {
        read(|registry| registry.file(self).is_some())
    }

    /// Another one for every text, and yet another one while the file isn't here. For whoever keeps what was drawn with it.
    pub fn stamp(self) -> u64 {
        read(|registry| match registry.file(self) {
            Some(file) => file.stamp,
            None => registry.gone.get(&self).map_or(0, |stamp| !stamp),
        })
    }

    /// What its stamp was when it was here last, for one that isn't.
    pub fn was(self, stamp: u64) {
        write(|registry| registry.gone.insert(self, stamp));
    }

    pub fn title(self) -> &'static str {
        read(|registry| registry.file(self).map(|file| file.title).or_else(|| registry.titles.get(&self).copied())).unwrap_or(self.0)
    }

    /// What a recipe calls it, for the time when its file isn't here. The first one to say it is right: a recipe can be from anyone.
    pub fn remember_title(self, title: &str) {
        let title: String = seen(title).trim().chars().take(40).collect();
        if !title.is_empty() && read(|registry| !registry.titles.contains_key(&self)) {
            write(|registry| _ = registry.titles.entry(self).or_insert_with(|| held(&title)));
        }
    }

    /// What its own text calls it, for one that isn't used yet.
    pub(crate) fn is_called(self, title: &'static str) {
        write(|registry| registry.titles.insert(self, title));
    }

    /// From now on it is what this file says.
    pub fn put(file: OwnFile) -> Self {
        let own = file.own;
        write(|registry| {
            registry.titles.insert(own, file.title);
            registry.files.insert(own, Arc::new(file));
        });
        own
    }

    /// `LOOK` is what this file says until the answer is dropped. One at a time: whoever comes second has it then.
    pub fn look_at(file: OwnFile) -> Look {
        let stamp = file.stamp;
        write(|registry| registry.look = Some(Arc::new(OwnFile { own: Self::LOOK, ..file })));
        Look(stamp)
    }

    pub fn take_away(self) -> bool {
        write(|registry| match registry.files.remove(&self) {
            Some(file) => registry.gone.insert(self, file.stamp).is_none_or(|_| true),
            None => false,
        })
    }

    /// It isn't used any more, as if its file had gone. For one that takes the graphics chip too long, with the stamp it had then.
    pub fn rest(self, stamp: u64) {
        let was_it = write(|registry| {
            let is_it = registry.file(self).is_some_and(|file| file.stamp == stamp);
            if is_it && self == Self::LOOK {
                registry.look = None;
            } else if is_it {
                registry.files.remove(&self);
                registry.gone.insert(self, stamp);
            }
            is_it
        });
        if was_it {
            write(|registry| registry.told.retain(|told| told(self)));
        }
    }

    pub fn when_one_rests(told: impl Fn(Self) -> bool + Send + Sync + 'static) {
        write(|registry| registry.told.push(Box::new(told)));
    }

    /// All that are here, by their names.
    pub fn all() -> Vec<Arc<OwnFile>> {
        let mut all: Vec<_> = read(|registry| registry.files.values().cloned().collect());
        all.sort_by_key(|file| (file.title.to_lowercase(), file.own));
        all
    }

    pub(crate) fn params(self) -> &'static [Param] {
        read(|registry| registry.file(self).map(|file| file.params)).unwrap_or_default()
    }
}

/// See `Own::look_at`.
pub struct Look(u64);

impl Drop for Look {
    fn drop(&mut self) {
        write(|registry| _ = registry.look.take_if(|file| file.stamp == self.0));
    }
}

/// The text for as long as the app runs. The same one is kept once.
pub fn held(text: &str) -> &'static str {
    static HELD: LazyLock<RwLock<HashSet<&'static str>>> = LazyLock::new(RwLock::default);
    if let Some(known) = HELD.read().unwrap_or_else(PoisonError::into_inner).get(text) {
        return known;
    }
    let mut held = HELD.write().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = held.get(text) {
        return known;
    }
    let text: &'static str = Box::leak(text.to_owned().into_boxed_str());
    held.insert(text);
    text
}

/// The same for sliders and for the names of their steps. A file that is saved again and again mostly has the same ones.
pub(super) fn params(sliders: Vec<Slider>) -> &'static [Param] {
    static NAMES: LazyLock<RwLock<HashSet<&'static [&'static str]>>> = LazyLock::new(RwLock::default);
    static PARAMS: LazyLock<RwLock<HashMap<String, &'static [Param]>>> = LazyLock::new(RwLock::default);
    let key = format!("{sliders:?}");
    let mut known = PARAMS.write().unwrap_or_else(PoisonError::into_inner);
    if let Some(params) = known.get(&key) {
        return params;
    }
    let names = |names: Vec<&'static str>| -> &'static [&'static str] {
        let mut known = NAMES.write().unwrap_or_else(PoisonError::into_inner);
        if let Some(names) = known.get(names.as_slice()) {
            return names;
        }
        let names: &'static [&'static str] = names.leak();
        known.insert(names);
        names
    };
    let params: Vec<Param> = sliders.iter().enumerate().map(|(slot, slider)| slider.param(slot, held, names)).collect();
    let params: &'static [Param] = params.leak();
    known.insert(key, params);
    params
}

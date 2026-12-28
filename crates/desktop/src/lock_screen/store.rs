//! macOS's own record of which wallpaper is chosen: `com.apple.wallpaper/Store/Index.plist`. Nothing here touches the disk.
//!
//! Every record is for a display, a Space, a display on a Space, or everything without one of its own. A record holds the
//! desktop and the screen saver apart (`individual`), both as one (`linked`), or the screen saver alone (`idle`).

use std::{collections::BTreeSet, path::PathBuf};

use objc2_foundation::{NSPropertyListFormat, NSString, NSURL};

use super::{CHOICE, PROVIDER};
use crate::plist::{self, Dict, Value};

const DISPLAYS: &str = "Displays";
const SPACES: &str = "Spaces";
const DEFAULT: &str = "Default";
/// Has a desktop only while "Show on all Spaces" is on.
const EVERYWHERE: &str = "AllSpacesAndDisplays";
const SYSTEM: &str = "SystemDefault";

const DESKTOP: &str = "Desktop";
const IDLE: &str = "Idle";
const LINKED: &str = "Linked";

const LANDSCAPES: &str = "com.apple.wallpaper.choice.aerials";

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Store {
    root: Dict,
    format: NSPropertyListFormat,
}

/// What a display is set to.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Chosen {
    pub provider: String,
    /// When, in seconds since 1970.
    pub at: f64,
    /// Where it is a picture of the user's, or one somebody set for them.
    pub file: Option<PathBuf>,
}

/// Which displays become Freshcoat's.
#[derive(Clone, Debug, Default)]
pub(crate) struct Wish {
    pub displays: Vec<String>,
    /// The other connected ones. They keep what they have, also where they only had it from a record for everything. So do
    /// the ones that are away and have a record.
    pub others: Vec<String>,
    pub has_main: bool,
    pub at: f64,
}

type Odd = &'static str;

impl Store {
    /// In seconds. Nobody knows which of two records that were set at once counts for macOS.
    const LATER: f64 = 1.0;

    pub fn read(bytes: &[u8]) -> Option<Self> {
        let (Value::Dict(root), format) = plist::parse_with_format(bytes)? else { return None };
        let parts = [DISPLAYS, SPACES, EVERYWHERE, SYSTEM].map(|key| root.get(key));
        // Something else altogether, or a shape no macOS had so far.
        let is_known = parts.iter().any(Option::is_some) && parts.iter().flatten().all(|part| part.dict().is_some());
        is_known.then_some(Self { root, format })
    }

    pub fn bytes(&self) -> Option<Vec<u8>> {
        plist::data(&self.root, self.format)
    }

    /// What a display shows on a Space.
    pub fn chosen(&self, space: Option<&str>, display: &str) -> Option<Chosen> {
        let part = desktop(self.record(space, display)?)?;
        Some(Chosen { provider: provider(part)?.to_owned(), at: set_at(part), file: picture(part) })
    }

    /// Which of macOS's moving landscapes a display shows on a Space, by the name of its file.
    pub fn landscape(&self, space: Option<&str>, display: &str) -> Option<String> {
        let part = desktop(self.record(space, display)?).filter(|part| provider(part) == Some(LANDSCAPES))?;
        let about = about(part)?;
        let id = about.dict()?.get("assetID")?.text()?;
        let is_name = !id.is_empty() && id.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '-');
        is_name.then(|| id.to_owned())
    }

    pub fn is_ours(&self, space: Option<&str>, display: &str) -> bool {
        self.record(space, display).is_some_and(is_ours)
    }

    /// Whether Freshcoat is chosen anywhere at all.
    pub fn has_ours(&self) -> bool {
        self.records().any(is_ours)
    }

    /// The Spaces macOS has something for.
    pub fn spaces(&self) -> impl Iterator<Item = &String> {
        dict(&self.root, SPACES).into_iter().flat_map(Dict::keys)
    }

    /// The same with Freshcoat chosen on the displays. None when they all have it already.
    pub fn choose(&self, wish: &Wish) -> Result<Option<Self>, Odd> {
        let mut root = self.root.clone();
        for record in of(&mut root, &wish.displays)? {
            self.give(record, wish.at)?;
        }
        let spaces = root.get_mut(SPACES).map(entries).transpose()?;
        for space in spaces.into_iter().flat_map(Dict::values_mut) {
            let space = entries(space)?;
            for record in of(space, &wish.displays)? {
                self.give(record, wish.at)?;
            }
            if let Some(record) = space.get_mut(DEFAULT).filter(|_| wish.has_main) {
                self.give(record, wish.at)?;
            }
        }
        if wish.has_main {
            // Giving "everywhere" a desktop it doesn't have would switch "Show on all Spaces" on.
            if let Some(record) = root.get_mut(EVERYWHERE).filter(|record| record.dict().is_some_and(|it| desktop(it).is_some())) {
                self.give(record, wish.at)?;
            }
            if let Some(record) = root.get_mut(SYSTEM) {
                self.give(record, wish.at)?;
            }
        }
        let mut next = Self { root, format: self.format };
        next.fill_in(self, wish)?;
        Ok((next != *self).then_some(next))
    }

    /// Records for displays that had none of their own: Freshcoat's where it would not be seen otherwise, and the old one where
    /// another display would turn into Freshcoat's.
    fn fill_in(&mut self, before: &Self, wish: &Wish) -> Result<(), Odd> {
        let spaces: Vec<String> = before.spaces().cloned().collect();
        for display in &wish.displays {
            if !self.is_ours(None, display) {
                let record = before.new_record(None, display, wish.at)?;
                inside(&mut self.root, DISPLAYS)?.insert(display.clone(), record);
            }
            for id in &spaces {
                // Nobody knows whether macOS asks the Space or the display first when both have no record for the two.
                if self.own(id, display).is_none_or(Dict::is_empty) && !self.default_of(id).is_some_and(is_ours) {
                    let record = before.new_record(Some(id), display, wish.at)?;
                    self.put(id, display, record)?;
                }
            }
        }
        for display in &before.others(wish) {
            if let (true, Some(old)) = (self.turned(before, None, display), before.record(None, display)) {
                let old = self.kept(before.of_display(display), old, wish.at)?;
                inside(&mut self.root, DISPLAYS)?.insert(display.clone(), old);
            }
            for id in &spaces {
                let is_new_default = self.default_of(id) != before.default_of(id);
                let is_bare = self.own(id, display).and_then(desktop).is_none();
                let is_open = is_bare && is_new_default || self.turned(before, Some(id), display);
                if let (true, Some(old)) = (is_open, before.record(Some(id), display)) {
                    let old = self.kept(before.own(id, display), old, wish.at)?;
                    self.put(id, display, old)?;
                }
            }
        }
        Ok(())
    }

    /// The displays that don't become Freshcoat's: the connected ones and every one the file knows.
    fn others(&self, wish: &Wish) -> BTreeSet<String> {
        let spaces = dict(&self.root, SPACES).into_iter().flat_map(Dict::values).filter_map(Value::dict);
        let holders = [&self.root].into_iter().chain(spaces);
        let known = holders.filter_map(|holder| dict(holder, DISPLAYS)).flat_map(Dict::keys);
        known.chain(&wish.others).filter(|display| !wish.displays.contains(display)).cloned().collect()
    }

    /// What another display had, with the screen saver of its own record there. Set later than Freshcoat where that would count
    /// for all Spaces and displays otherwise.
    fn kept(&self, own: Option<&Dict>, old: &Dict, at: f64) -> Result<Value, Odd> {
        let own = own.filter(|own| *own != old && (own.contains_key(IDLE) || own.contains_key(LINKED)));
        let mut old = old.clone();
        if dict(&self.root, EVERYWHERE).is_some_and(|everywhere| desktop(everywhere).is_some()) {
            let is_linked = desktop(&old).is_some_and(|part| dict(&old, LINKED) == Some(part));
            if let Some(Value::Dict(part)) = old.get_mut(if is_linked { LINKED } else { DESKTOP }) {
                part.insert("LastSet".into(), Value::Date(at + Self::LATER));
            }
        }
        let (Some(own), Some(part)) = (own, desktop(&old)) else { return Ok(Value::Dict(old)) };
        let mut own = own.clone();
        put_desktop(&mut own, part.clone())?;
        Ok(Value::Dict(own))
    }

    fn turned(&self, before: &Self, space: Option<&str>, display: &str) -> bool {
        self.is_ours(space, display) && !before.is_ours(space, display)
    }

    /// The record that counts, from the closest to the most general one. What was picked for all Spaces later than that one
    /// counts more: macOS can leave the old records of single displays behind.
    fn record(&self, space: Option<&str>, display: &str) -> Option<&Dict> {
        let own = space.and_then(|space| self.own(space, display));
        let of_display = self.of_display(display);
        let of_space = space.and_then(|space| self.default_of(space));
        let rest = [dict(&self.root, EVERYWHERE), dict(&self.root, SYSTEM)];
        let closest = [own, of_display, of_space].into_iter().chain(rest).flatten().find(|record| desktop(record).is_some())?;
        Some(self.outdoes(closest).unwrap_or(closest))
    }

    fn outdoes(&self, record: &Dict) -> Option<&Dict> {
        let everywhere = dict(&self.root, EVERYWHERE)?;
        let at = |record| desktop(record).map(set_at);
        (at(everywhere)? > at(record)?).then_some(everywhere)
    }

    fn of_display(&self, display: &str) -> Option<&Dict> {
        dict(dict(&self.root, DISPLAYS)?, display)
    }

    fn own(&self, space: &str, display: &str) -> Option<&Dict> {
        dict(dict(dict(&self.root, SPACES)?, space).and_then(|space| dict(space, DISPLAYS))?, display)
    }

    fn default_of(&self, space: &str) -> Option<&Dict> {
        dict(dict(dict(&self.root, SPACES)?, space)?, DEFAULT)
    }

    fn put(&mut self, space: &str, display: &str, record: Value) -> Result<(), Odd> {
        inside(inside(inside(&mut self.root, SPACES)?, space)?, DISPLAYS)?.insert(display.to_owned(), record);
        Ok(())
    }

    fn records(&self) -> impl Iterator<Item = &Dict> {
        fn of_displays(holder: Option<&Dict>) -> Vec<&Dict> {
            holder.into_iter().flat_map(Dict::values).filter_map(Value::dict).collect()
        }
        let spaces = of_displays(dict(&self.root, SPACES));
        let on_spaces: Vec<&Dict> = spaces.iter().flat_map(|space| of_displays(dict(space, DISPLAYS))).collect();
        let defaults: Vec<&Dict> = spaces.iter().filter_map(|space| dict(space, DEFAULT)).collect();
        let general = [EVERYWHERE, SYSTEM].into_iter().filter_map(|key| dict(&self.root, key));
        general.chain(of_displays(dict(&self.root, DISPLAYS))).chain(defaults).chain(on_spaces)
    }

    /// A full record, made from what the display has now. Only shapes that are in the file already: one macOS can't read
    /// makes it forget every wallpaper.
    fn new_record(&self, space: Option<&str>, display: &str, at: f64) -> Result<Value, Odd> {
        let old = self.record(space, display).or_else(|| self.records().find(|record| desktop(record).is_some()));
        let mut record = Value::Dict(old.ok_or("nothing to go by")?.clone());
        if record.dict().is_some_and(is_ours) {
            return Ok(record);
        }
        self.give(&mut record, at)?;
        Ok(record)
    }

    /// Makes Freshcoat the desktop of one record. The screen saver stays.
    fn give(&self, record: &mut Value, at: f64) -> Result<(), Odd> {
        let Value::Dict(record) = record else { return Err("a record") };
        // It says nothing about anything, so nothing is missing in it either.
        if record.is_empty() || is_ours(record) && self.outdoes(record).is_none_or(is_ours) {
            return Ok(());
        }
        let old = match desktop(record) {
            Some(old) => old.clone(),
            // The screen saver alone: how a desktop is written is copied from another record.
            None => self.records().find_map(desktop).ok_or("no desktop to go by")?.clone(),
        };
        put_desktop(record, ours(old, at)?)
    }
}

/// Replaces the desktop of a record. The screen saver stays, also where both were one.
fn put_desktop(record: &mut Dict, part: Dict) -> Result<(), Odd> {
    let has_desktop = record.get(DESKTOP).is_some_and(|part| part.dict().is_none_or(|part| !part.is_empty()));
    let is_linked = record.contains_key(LINKED) && (!has_desktop || record.get("Type").and_then(Value::text) == Some("linked"));
    record.insert(DESKTOP.into(), Value::Dict(part));
    if is_linked && let Some(linked) = record.remove(LINKED) {
        record.insert(IDLE.into(), linked);
    }
    if is_linked || !has_desktop {
        if !record.contains_key(IDLE) {
            return Err("a record without a screen saver");
        }
        record.insert("Type".into(), Value::Text("individual".into()));
    }
    Ok(())
}

/// The desktop's part with Freshcoat as its choice.
fn ours(mut part: Dict, at: f64) -> Result<Dict, Odd> {
    let Some(Value::Dict(content)) = part.get_mut("Content") else { return Err("a choice") };
    let choice = [
        ("Provider".to_owned(), Value::Text(PROVIDER.into())),
        ("Files".to_owned(), Value::List(Vec::new())),
        ("Configuration".to_owned(), Value::Data(CHOICE.into())),
    ];
    content.insert("Choices".into(), Value::List(vec![Value::Dict(choice.into())]));
    // A folder of changing pictures would go on changing.
    if let Some(shuffle) = content.get_mut("Shuffle") {
        *shuffle = Value::Text("$null".into());
    }
    part.insert("LastSet".into(), Value::Date(at));
    Ok(part)
}

fn dict<'a>(dict: &'a Dict, key: &str) -> Option<&'a Dict> {
    dict.get(key)?.dict()
}

fn entries(value: &mut Value) -> Result<&mut Dict, Odd> {
    if let Value::Dict(entries) = value { Ok(entries) } else { Err("a list of records") }
}

/// The dictionary under a key, made when it is missing.
fn inside<'a>(dict: &'a mut Dict, key: &str) -> Result<&'a mut Dict, Odd> {
    entries(dict.entry(key.to_owned()).or_insert_with(|| Value::Dict(Dict::new())))
}

/// The records these displays have of their own in the file, or on a Space.
fn of<'a>(holder: &'a mut Dict, displays: &[String]) -> Result<Vec<&'a mut Value>, Odd> {
    let Some(records) = holder.get_mut(DISPLAYS) else { return Ok(Vec::new()) };
    Ok(entries(records)?.iter_mut().filter(|(display, _)| displays.contains(display)).map(|(_, record)| record).collect())
}

/// The part that says what the desktop shows.
fn desktop(record: &Dict) -> Option<&Dict> {
    let is_linked = record.get("Type").and_then(Value::text) == Some("linked");
    let (first, second) = if is_linked { (LINKED, DESKTOP) } else { (DESKTOP, LINKED) };
    [first, second].into_iter().filter_map(|key| dict(record, key)).find(|part| provider(part).is_some())
}

fn provider(part: &Dict) -> Option<&str> {
    dict(part, "Content")?.get("Choices")?.list()?.first()?.dict()?.get("Provider")?.text()
}

/// In seconds since 1970.
fn set_at(part: &Dict) -> f64 {
    if let Some(Value::Date(at)) = part.get("LastSet") { *at } else { 0.0 }
}

/// What a choice's provider keeps about it.
fn about(part: &Dict) -> Option<Value> {
    plist::parse(dict(part, "Content")?.get("Choices")?.list()?.first()?.dict()?.get("Configuration")?.data()?)
}

/// The file of a choice that is a picture.
fn picture(part: &Dict) -> Option<PathBuf> {
    let about = about(part)?;
    let url = dict(about.dict()?, "url")?.get("relative")?.text()?;
    let path = NSURL::URLWithString(&NSString::from_str(url)).filter(|url| url.isFileURL())?.path()?;
    Some(path.to_string().into())
}

fn is_ours(record: &Dict) -> bool {
    desktop(record).and_then(provider) == Some(PROVIDER)
}

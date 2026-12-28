//! One change taken back, or made again, in a document that others may have changed since.

use freshcoat_kit::{Picture, PictureID, SunLight, WallpaperCollection};

/// Sets each of these fields to what it is in `$to`, where the change is about it and nobody changed it since.
macro_rules! turn {
    ($now:ident, $from:ident, $to:ident: $($($field:ident).+),+) => {$(
        if $from.$($field).+ != $to.$($field).+ && $now.$($field).+ == $from.$($field).+ {
            $now.$($field).+.clone_from(&$to.$($field).+);
        }
    )+};
}

/// `now` with the change that made `to` out of `from`. What was changed since then stays.
pub trait Turn: Clone {
    fn turned(&self, from: &Self, to: &Self) -> Self;
}

impl Turn for Picture {
    fn turned(&self, from: &Self, to: &Self) -> Self {
        let mut now = self.clone();
        turn!(now, from, to: name, recipe, counts_as_dark);
        if from.deleted_at.is_some() != to.deleted_at.is_some() && now.deleted_at.is_some() == from.deleted_at.is_some() {
            now.deleted_at = to.deleted_at;
        }
        now
    }
}

impl Turn for WallpaperCollection {
    fn turned(&self, from: &Self, to: &Self) -> Self {
        let mut now = self.clone();
        turn!(now, from, to: name, mode, single, interval.minutes, interval.random, interval.day_start, sun.picture, focus, dark_only);
        if from.deleted_at.is_some() != to.deleted_at.is_some() && now.deleted_at.is_some() == from.deleted_at.is_some() {
            now.deleted_at = to.deleted_at;
        }
        if from.pictures != to.pictures {
            now.pictures = turned(&now.pictures, &from.pictures, &to.pictures);
        }
        for light in SunLight::ALL {
            macro_rules! turn_light {
                ($($field:ident).+) => {
                    let (then, wanted) = (from.$($field).+.get(&light), to.$($field).+.get(&light));
                    if then != wanted && now.$($field).+.get(&light) == then {
                        match wanted {
                            Some(wanted) => now.$($field).+.insert(light, wanted.clone()),
                            None => now.$($field).+.remove(&light),
                        };
                    }
                };
            }
            turn_light!(sun.swaps);
            turn_light!(sun.starts);
        }
        now
    }
}

/// What came goes, what went comes back at its place, and the order is the old one unless somebody sorted since.
fn turned(now: &[PictureID], from: &[PictureID], to: &[PictureID]) -> Vec<PictureID> {
    if now == from {
        return to.to_vec();
    }
    let mut next: Vec<PictureID> = now.iter().filter(|id| !from.contains(id) || to.contains(id)).cloned().collect();
    let stays = |id: &&PictureID| from.contains(id) && to.contains(id) && now.contains(id);
    let order = |list: &[PictureID]| list.iter().filter(stays).cloned().collect::<Vec<_>>();
    if order(&next) == order(from) {
        // Not always as many: a file from elsewhere can name one twice.
        for (id, old) in next.iter_mut().filter(|id| stays(&&**id)).zip(order(to)) {
            *id = old;
        }
    }
    for (index, id) in to.iter().enumerate().filter(|(_, id)| !from.contains(id)) {
        if next.contains(id) {
            continue;
        }
        let before = to[..index].iter().rev().find_map(|before| next.iter().position(|other| other == before));
        next.insert(before.map_or(0, |before| before + 1), id.clone());
    }
    next
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(of: &str) -> Vec<PictureID> {
        of.chars().map(String::from).collect()
    }

    #[test]
    fn a_list_goes_back_around_what_was_changed_since() {
        for (from, to, now, then) in [
            ("abc", "cab", "abc", "cab"),
            // Something was added since.
            ("abc", "cab", "abxc", "caxb"),
            // Sorted once more since, so this order counts no more.
            ("abc", "cab", "bac", "bac"),
            // Two came, one of them was taken out again since.
            ("abXY", "ab", "aYb", "ab"),
            // One went, and the others were sorted since.
            ("ac", "abc", "ca", "cab"),
            ("bc", "abc", "bcd", "abcd"),
            ("aab", "ba", "aabx", "babx"),
        ] {
            assert_eq!(turned(&list(now), &list(from), &list(to)), list(then), "{from} to {to} in {now}");
        }
    }

    #[test]
    fn only_what_the_change_was_about_goes_back() {
        let before = WallpaperCollection::new("Posters", list("abc"));
        let after = WallpaperCollection { name: "Sheets".into(), dark_only: true, ..before.clone() };
        let mut now = after.clone();
        now.name = "Walls".into();
        now.interval.minutes = 5;
        let back = now.turned(&after, &before);
        assert_eq!((back.name.as_str(), back.dark_only, back.interval.minutes), ("Walls", false, 5));
        assert_eq!(back.turned(&before, &after).name, "Walls");
    }

    #[test]
    fn a_light_goes_back_alone() {
        let mut before = WallpaperCollection::new("Day", list("abc"));
        before.sun.swaps.insert(SunLight::Dawn, "b".into());
        let mut after = before.clone();
        after.sun.swaps.insert(SunLight::Dawn, "c".into());
        let mut now = after.clone();
        now.sun.swaps.insert(SunLight::Noon, "a".into());
        let back = now.turned(&after, &before);
        assert_eq!(back.sun.swaps.into_iter().collect::<Vec<_>>(), [(SunLight::Dawn, "b".into()), (SunLight::Noon, "a".into())]);
    }
}

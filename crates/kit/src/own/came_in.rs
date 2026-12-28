//! Files that became included shapes. Whoever has such a file keeps it, and its pictures stay as they are.

use super::{Own, stamp};
use crate::{effects::EffectKind, shapes::ShapeKind};

/// By the stamp of the text. `crates/render/tests/data` has the texts, and a test there compares how the two look.
const CAME_IN: [(ShapeKind, u64); 1] = [(ShapeKind::Pleats, 0x5aec_dd07_4516_33fa)];

pub(super) fn by_stamp(stamp: u64) -> Option<ShapeKind> {
    CAME_IN.iter().find(|(_, own)| *own == stamp).map(|(kind, _)| *kind)
}

/// The included shape that was made from exactly this text.
pub(crate) fn came_in(text: &str) -> Option<ShapeKind> {
    by_stamp(stamp(text))
}

impl Own {
    /// The included shape that was made from its file, as long as nobody changed that.
    pub fn came_in(self) -> Option<ShapeKind> {
        self.file().and_then(|file| by_stamp(file.stamp))
    }
}

/// What a file is called here. An included one has its name to itself.
pub(super) fn title_beside(title: String, stamp: u64) -> String {
    let is_same = |other: &str| other.eq_ignore_ascii_case(&title);
    let is_taken = ShapeKind::ALL.iter().any(|kind| is_same(kind.title())) || EffectKind::ALL.iter().any(|kind| is_same(kind.title()));
    if is_taken && by_stamp(stamp).is_none() { format!("{title} 2") } else { title }
}

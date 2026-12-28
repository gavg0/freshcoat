//! What the Studio is at and nobody has kept yet. It lies in a file of its own, so it is there again after Freshcoat was quit,
//! updated or killed.

use std::{
    fs, io,
    sync::{Arc, Mutex, PoisonError},
};

use freshcoat_kit::WallpaperFolder;
use gpui::Context;
use serde::{Deserialize, Serialize};

use super::{Draft, WallpaperModel};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Unfinished {
    pub draft: Draft,
    /// "Lone Tree". Its file only has a number for a name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo_name: Option<String>,
}

#[derive(Default)]
pub(super) struct Kept {
    now: Option<Unfinished>,
    /// The newest is the only one that may still be written: they are on threads of their own, and the last one can be the first.
    turn: Arc<Mutex<u64>>,
}

fn write(folder: &WallpaperFolder, work: Option<&Unfinished>) -> io::Result<()> {
    match work {
        Some(work) => folder.write(work, &folder.draft()),
        None => match fs::remove_file(folder.draft()) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        },
    }
}

impl WallpaperModel {
    pub fn unfinished(&self) -> Option<&Unfinished> {
        self.kept.now.as_ref()
    }

    /// From the last time. What can't be read, also because a newer version wrote it, is put aside and in nobody's way.
    pub(super) fn read_unfinished(&mut self) {
        let file = self.folder.draft();
        self.kept.now = self.folder.read(&file);
        if self.kept.now.is_none() && file.exists() {
            let _ = fs::rename(&file, file.with_file_name("draft-unreadable.json"));
        }
    }

    /// While somebody works. None: all of it is in the library, or it was taken back.
    pub fn set_unfinished(&mut self, work: Option<Unfinished>, cx: &mut Context<Self>) {
        if self.kept.now == work {
            return;
        }
        self.kept.now.clone_from(&work);
        let (folder, turn) = (self.folder.clone(), self.kept.turn.clone());
        let own = self.next_turn();
        let written = move || {
            let turn = turn.lock().unwrap_or_else(PoisonError::into_inner);
            if *turn == own {
                // Leaving the Studio and quitting try again.
                let _ = write(&folder, work.as_ref());
            }
        };
        cx.background_executor().spawn(async move { written() }).detach();
        cx.notify();
    }

    /// Not wanted any more. Undo brings it back.
    pub fn throw_unfinished_away(&mut self, cx: &mut Context<Self>) {
        let Some(work) = self.kept.now.clone() else { return };
        self.draft = None;
        self.set_unfinished(None, cx);
        self.show_with(format!("Threw {} away", work.draft.name), "Undo", cx, move |model, cx| {
            if model.kept.now.is_none() {
                model.set_unfinished(Some(work.clone()), cx);
            }
        });
    }

    fn next_turn(&self) -> u64 {
        let mut turn = self.kept.turn.lock().unwrap_or_else(PoisonError::into_inner);
        *turn += 1;
        *turn
    }

    /// Writes it here and now. False when there is no room for it.
    pub fn save_unfinished(&self) -> bool {
        self.next_turn();
        write(&self.folder, self.kept.now.as_ref()).is_ok()
    }
}

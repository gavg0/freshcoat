//! What you were told about Freshcoat already, the introduction and the tips on the pages, and what it learned from you.

use freshcoat_kit::Taste;
use gpui::Context;

use super::WallpaperModel;

impl WallpaperModel {
    /// Whether the introduction was seen to its end or skipped.
    pub fn knows_freshcoat(&self) -> bool {
        self.settings.knows_freshcoat
    }

    pub fn end_introduction(&mut self, cx: &mut Context<Self>) {
        if !self.settings.knows_freshcoat {
            // Also when it can't be saved, or it would begin again at once.
            self.settings.knows_freshcoat = true;
            self.change_settings(|_| {}, cx);
            // What it tried out is nothing to go back through.
            self.forget_steps();
        }
    }

    /// Shows it once more, and afterwards the tips too.
    pub fn introduce_again(&mut self, cx: &mut Context<Self>) {
        self.change_settings(|settings| (settings.knows_freshcoat, settings.known_tips) = (false, Vec::new()), cx);
    }

    /// What Shuffle has learned from "Keep" and "Not this".
    pub fn taste(&self) -> &Taste {
        &self.settings.shuffle_taste
    }

    pub fn set_taste(&mut self, taste: &Taste, cx: &mut Context<Self>) {
        if *self.taste() != *taste {
            // Also when it can't be saved, or the page would show another one than it uses.
            self.settings.shuffle_taste.clone_from(taste);
            self.change_settings(|_| {}, cx);
        }
    }

    pub fn knows_tip(&self, tip: &str) -> bool {
        self.settings.known_tips.iter().any(|known| known == tip)
    }

    pub fn know_tip(&mut self, tip: &str, cx: &mut Context<Self>) {
        if !self.knows_tip(tip) {
            self.settings.known_tips.push(tip.to_owned());
            self.change_settings(|_| {}, cx);
        }
    }
}

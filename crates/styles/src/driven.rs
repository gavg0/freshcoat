//! For the lab and the tests: what a hand does, without one.

use freshcoat_kit::{
    Dice, Recipe,
    styles::{Hue, Wish},
};
use gpui::Context;

use crate::page::StylesPage;

#[doc(hidden)]
impl StylesPage {
    pub fn seed(&mut self, seed: u64) {
        self.roll.dice = Dice::new(seed);
    }

    pub fn pick_style(&mut self, name: &str, with: bool, cx: &mut Context<Self>) -> bool {
        let key = self.strips.all.iter().find(|strip| strip.style.id == name || strip.style.name == name).map(|strip| strip.key);
        if let Some(key) = key {
            self.pick(key, with, cx);
        }
        key.is_some()
    }

    pub fn press_more(&mut self, cx: &mut Context<Self>) {
        self.more(cx);
    }

    pub fn press_all(&mut self, cx: &mut Context<Self>) {
        self.take_all(cx);
    }

    pub fn press_tile(&mut self, round: usize, tile: usize, cx: &mut Context<Self>) {
        self.turn((round, tile), cx);
    }

    /// A pull across these.
    pub fn pull(&mut self, tiles: &[(usize, usize)], cx: &mut Context<Self>) {
        for (order, at) in tiles.iter().enumerate() {
            let middle = self.on_screen(*at).center();
            if order == 0 { self.begin_pull(middle, cx) } else { self.pull_to(middle, cx) }
        }
    }

    pub fn let_go(&mut self, cx: &mut Context<Self>) {
        self.end_pull(cx);
    }

    pub fn more_like(&mut self, round: usize, tile: usize, cx: &mut Context<Self>) {
        self.like((round, tile), None, cx);
    }

    pub fn wish_for(&mut self, hue: Option<Hue>, wild: f32, cx: &mut Context<Self>) {
        self.wish = Wish { hue, wild };
        self.again(false, cx);
    }

    pub fn rounds(&self) -> usize {
        self.roll.batches.len()
    }

    pub fn round(&self, at: usize) -> Vec<(String, Recipe, bool)> {
        let tiles = self.roll.batches[at].tiles.iter().enumerate();
        tiles.map(|(tile, own)| (own.name.to_string(), own.recipe.clone(), self.is_taken((at, tile)))).collect()
    }

    pub fn collection(&self) -> Option<&str> {
        self.keeping.collection.as_deref()
    }

    pub fn styles(&self) -> Vec<String> {
        self.strips.all.iter().map(|strip| strip.style.name.clone()).collect()
    }

    pub fn is_on_the_wall(&self) -> bool {
        !self.is_open()
    }

    pub fn own_names(&self) -> Vec<String> {
        self.yours.iter().map(|own| own.name.to_string()).collect()
    }
}

//! The styles side by side, like a paint card: how wide each strip is, and which one the pointer means.

use std::sync::Arc;

use freshcoat_kit::{Recipe, Style};
use freshcoat_ui::{FADE, Follow, HOVER, Motion};
use gpui::Window;

use crate::sizes::Sizes;

/// Without a swing: an edge that goes too far would open a gap to the next one.
pub(crate) const fn even(response: f32) -> Motion {
    Motion::Spring { response, damping: 1.0 }
}

const WIDTH: Motion = even(0.42);
/// Right under the pointer.
const QUICK: Motion = even(0.2);
const NAME: Motion = even(0.5);

pub struct Strip {
    pub key: u64,
    pub style: Arc<Style>,
    pub cover: Recipe,
    /// Its left edge.
    pub x: Follow,
    /// Darker at the bottom, so its name can be read.
    pub shade: Follow,
    /// The large name while it is picked, where it stands and how large it is.
    pub name: Follow,
    pub at: (Follow, Follow),
    pub size: Follow,
    pub stretch: Follow,
    /// The small name under the pointer.
    pub near: Follow,
    /// The name under the strip before one is picked.
    pub label: Follow,
}

impl Strip {
    fn new(key: u64, style: Arc<Style>, cover: Recipe, x: f32) -> Self {
        Self {
            key,
            style,
            cover,
            x: Follow::new(x, WIDTH),
            shade: Follow::new(0.0, FADE),
            name: Follow::new(0.0, FADE),
            at: (Follow::new(0.0, NAME), Follow::new(0.0, NAME)),
            size: Follow::new(0.0, NAME),
            stretch: Follow::new(100.0, NAME),
            near: Follow::new(0.0, HOVER),
            label: Follow::new(0.0, HOVER),
        }
    }
}

pub struct Strips {
    pub all: Vec<Strip>,
    /// Up to two.
    pub picked: Vec<u64>,
    /// The one under the pointer, and where the pointer is.
    pub over: Option<usize>,
    pub x: f32,
    next: u64,
}

impl Strips {
    /// Freshcoat's own, spread over the whole width.
    pub fn new(width: f32) -> Self {
        let mut own = Self { all: Vec::new(), picked: Vec::new(), over: None, x: 0.0, next: 0 };
        let all = Style::all();
        for (at, style) in all.iter().enumerate() {
            let Some(cover) = style.covers.first() else { continue };
            let key = own.key();
            own.all.push(Strip::new(key, style.clone(), cover.clone(), width * at as f32 / all.len() as f32));
        }
        own
    }

    fn key(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    pub fn insert(&mut self, at: usize, style: Arc<Style>, cover: Recipe, width: f32) -> u64 {
        let key = self.key();
        let at = at.min(self.all.len());
        let x = self.all.get(at).map_or(width, |next| next.x.at());
        self.all.insert(at, Strip::new(key, style, cover, x));
        key
    }

    pub fn place(&self, key: u64) -> Option<usize> {
        self.all.iter().position(|strip| strip.key == key)
    }

    pub fn get(&self, key: u64) -> Option<&Strip> {
        self.all.iter().find(|strip| strip.key == key)
    }

    pub fn of(&self, style: &str) -> Option<u64> {
        self.all.iter().find(|strip| strip.style.id == style).map(|strip| strip.key)
    }

    pub fn is_picked(&self, at: usize) -> bool {
        self.picked.contains(&self.all[at].key)
    }

    pub fn is_open(&self) -> bool {
        self.picked.is_empty()
    }

    /// Only Freshcoat's own, nothing picked. The widths go on from where they are.
    pub fn begin_again(&mut self) {
        self.picked.clear();
        self.over = None;
        let own = Style::all();
        self.all.retain(|strip| own.iter().any(|style| style.id == strip.style.id));
    }

    /// How wide a picked one is.
    pub fn wide(&self, sizes: &Sizes) -> f32 {
        sizes.width
            * if self.picked.len() > 1 {
                0.3
            } else if sizes.is_small {
                0.45
            } else {
                0.43
            }
    }

    /// Where the edges belong while nobody points at one. What the pointer is on is always decided here, so nothing slips away
    /// from under it.
    pub fn rest(&self, sizes: &Sizes) -> Vec<f32> {
        let (count, picked) = (self.all.len(), self.picked.len());
        if picked == 0 {
            return (0..=count).map(|at| sizes.width * at as f32 / count.max(1) as f32).collect();
        }
        let wide = self.wide(sizes);
        let slim = (sizes.width - wide * picked as f32) / (count - picked).max(1) as f32;
        let mut edges = vec![0.0];
        for at in 0..count {
            edges.push(edges[at] + if self.is_picked(at) { wide } else { slim });
        }
        edges
    }

    pub fn hit(&self, x: f32, sizes: &Sizes) -> Option<usize> {
        let edges = self.rest(sizes);
        (!self.all.is_empty() && (0.0..=sizes.width).contains(&x))
            .then(|| edges[1..].iter().position(|edge| x < *edge).unwrap_or(self.all.len() - 1))
    }

    /// Where the edges go now.
    pub fn edges(&self, sizes: &Sizes) -> Vec<f32> {
        let rest = self.rest(sizes);
        let Some(over) = self.over.filter(|over| *over < self.all.len()) else { return rest };
        if self.is_open() {
            return swollen(&rest, self.x, sizes.width);
        }
        if self.is_picked(over) {
            return rest;
        }
        // The slim ones on both sides make room, the picked ones keep their width.
        let is_slim = |at: usize| at != over && !self.is_picked(at);
        let slim = rest[over + 1] - rest[over];
        let more = (if sizes.is_small { 108.0 } else { 124.0 } - slim).max(0.0);
        let room = [0..over, over + 1..self.all.len()].map(|side| side.filter(|at| is_slim(*at)).count() as f32 * slim);
        // Around the pointer, as far as each side has something to give.
        const MOST: f32 = 0.55;
        let share = ((self.x - rest[over]) / slim).clamp(0.0, 1.0);
        let left = (more * share).min(room[0] * MOST);
        let right = (more - left).min(room[1] * MOST);
        let left = (more - right).min(room[0] * MOST);
        let less = [left / room[0].max(1.0), right / room[1].max(1.0)];
        let mut edges = vec![0.0];
        for at in 0..self.all.len() {
            let own = rest[at + 1] - rest[at];
            let own = match () {
                () if at == over => own + left + right,
                () if is_slim(at) => own * (1.0 - less[usize::from(at > over)]),
                () => own,
            };
            edges.push(edges[at] + own);
        }
        edges
    }

    /// Tells every strip where it is going, and goes there, or is there `at_once`.
    pub fn step(&mut self, sizes: &Sizes, has_settled: bool, at_once: bool, window: &Window) {
        let (edges, is_open) = (self.edges(sizes), self.is_open());
        let motion = if self.over.is_some() && (is_open || has_settled) { QUICK } else { WIDTH };
        let picked: Vec<bool> = (0..self.all.len()).map(|at| self.is_picked(at)).collect();
        for (at, strip) in self.all.iter_mut().enumerate() {
            strip.x.set_motion(motion);
            if at_once {
                strip.x.snap(edges[at])
            } else {
                strip.x.to(edges[at])
            }
            strip.x.now(window);
            let (is_picked, is_over) = (picked[at], self.over == Some(at));
            strip.shade.to(f32::from(is_picked || is_over && !is_open));
            strip.name.to(f32::from(is_picked));
            strip.near.to(f32::from(is_over && !is_open && !is_picked));
            strip.label.to(f32::from(is_over && is_open));
            let seen = [&mut strip.shade, &mut strip.name, &mut strip.near, &mut strip.label];
            let name = [&mut strip.at.0, &mut strip.at.1, &mut strip.size, &mut strip.stretch];
            for value in seen.into_iter().chain(name) {
                value.now(window);
            }
        }
    }

    /// Where a strip is in this frame, and how wide.
    pub fn now(&self, at: usize, width: f32) -> (f32, f32) {
        let x = self.all[at].x.at();
        (x, (self.all.get(at + 1).map_or(width, |next| next.x.at()) - x).max(0.0))
    }
}

/// The same swelling as in the introduction: everything opens around the pointer, which stays on the same spot of the same
/// picture.
fn swollen(rest: &[f32], x: f32, width: f32) -> Vec<f32> {
    const MUCH: f32 = 3.6;
    const WIDE: f32 = 0.62;
    /// Half the root of pi: what is under a bell of this width.
    const BELL: f32 = 0.886_226_9;
    let count = (rest.len() - 1) as f32;
    let unit = width / count;
    let at = (x / unit).clamp(0.02, count - 0.02);
    let x = at * unit;
    let all = |t: f32| t + MUCH * WIDE * BELL * erf((t - at) / WIDE);
    let (from, middle, to) = (all(0.0), all(at), all(count));
    let edge = |i: usize| {
        let i = i as f32;
        if i <= at { x - x * (middle - all(i)) / (middle - from) } else { x + (width - x) * (all(i) - middle) / (to - middle) }
    };
    (0..rest.len()).map(edge).collect()
}

/// Close to the integral of a bell curve, to the third digit.
fn erf(x: f32) -> f32 {
    let t = x.abs();
    let sum = 1.0 + 0.278_393 * t + 0.230_389 * t.powi(2) + 0.000_972 * t.powi(3) + 0.078_108 * t.powi(4);
    (1.0 - sum.powi(-4)) * x.signum()
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOWS: [(f32, f32); 4] = [(1060.0, 700.0), (1440.0, 900.0), (1728.0, 1080.0), (2560.0, 1080.0)];

    fn strips(picked: &[usize]) -> Strips {
        let mut own = Strips::new(1000.0);
        own.picked = picked.iter().map(|at| own.all[*at].key).collect();
        own
    }

    #[test]
    fn what_the_pointer_is_on_stays_under_it() {
        for (width, height) in WINDOWS {
            let sizes = Sizes::new(width, height);
            for picked in [&[][..], &[0], &[4], &[10], &[2, 7]] {
                let mut own = strips(picked);
                for step in 0..=400 {
                    own.x = width * step as f32 / 400.0;
                    own.over = own.hit(own.x, &sizes);
                    let (over, edges) = (own.over.expect("on the strips"), own.edges(&sizes));
                    assert_eq!(edges.len(), own.all.len() + 1);
                    assert!(edges[0].abs() < 0.01 && (edges[own.all.len()] - width).abs() < 0.5, "{edges:?}");
                    assert!(edges.windows(2).all(|pair| pair[1] - pair[0] > 8.0), "every strip can be seen: {edges:?}");
                    assert!(edges[over] - 1.0 <= own.x && own.x <= edges[over + 1] + 1.0, "{picked:?} at {}: {edges:?}", own.x);
                }
            }
        }
    }

    #[test]
    fn a_slim_one_opens_and_the_picked_one_keeps_its_width() {
        let sizes = Sizes::new(1728.0, 1080.0);
        let mut own = strips(&[4]);
        let rest = own.rest(&sizes);
        own.x = (rest[8] + rest[9]) / 2.0;
        own.over = own.hit(own.x, &sizes);
        let edges = own.edges(&sizes);
        assert_eq!(own.over, Some(8));
        assert!(edges[9] - edges[8] > 120.0);
        assert!((edges[5] - edges[4] - own.wide(&sizes)).abs() < 0.01);
    }

    #[test]
    fn beginning_again_keeps_only_what_was_there() {
        let mut own = strips(&[]);
        let style = own.all[3].style.clone();
        let cover = own.all[3].cover.clone();
        let mut new = (*style).clone();
        new.id = "mine".into();
        let key = own.insert(4, Arc::new(new), cover, 1000.0);
        own.picked = vec![key];
        assert_eq!((own.place(key), own.of("mine")), (Some(4), Some(key)));
        own.begin_again();
        assert_eq!((own.all.len(), own.is_open()), (Style::all().len(), true));
    }
}

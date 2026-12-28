//! One drum: tiles around a wheel that somebody turns, throws or lets spin.

use freshcoat_ui::{Follow, Motion, SNAPPY, sound::Dial};
use gpui::App;

use crate::one::swipe::{Fingers, Pull, Swipe};

/// At 1440 × 900 points: how far the tiles are from the axis, and the tile in the middle.
const RADIUS: f32 = 295.0;
pub const TILE: [f32; 2] = [196.0, 122.0];
/// The angle between two tiles.
const STEP: f32 = 0.436;
/// How far a hand pulls for one tile.
pub const PITCH: f32 = RADIUS * STEP;
/// Tiles further round than this are gone.
const LAST: f32 = 1.45;
/// Slower than this, in tiles a second, the picture follows the hand.
const FOLLOWS: f32 = 7.0;
/// A throw goes on for so many seconds of its speed, and at most so far.
const CARRIES: f32 = 0.22;
const FURTHEST: f32 = 9.0;
/// A spin goes round at least so many tiles.
const SPINS: f32 = 15.0;
const LANDS: Motion = Motion::Spring { response: 0.5, damping: 0.86 };

pub struct Drum {
    /// Which tile is in the middle. It counts on after the last one.
    at: Follow,
    count: usize,
    hand: Swipe,
    from: f32,
    speed: f32,
    dial: Dial,
}

/// A tile that can be seen: which one, how far it is off the middle, and where that is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub index: usize,
    pub off: f32,
    /// From the drum's middle to the tile's.
    pub down: f32,
    pub wide: f32,
    pub high: f32,
    /// How much of its light it has.
    pub light: f32,
}

fn seen(index: usize, off: f32, unit: f32) -> Option<Seen> {
    let angle = off * STEP;
    if angle.abs() >= LAST {
        return None;
    }
    let turned = angle.cos();
    Some(Seen {
        index,
        off,
        down: RADIUS * angle.sin() * unit,
        wide: TILE[0] * (1.0 - 0.157 * (1.0 - turned)) * unit,
        high: (TILE[1] * turned).max(2.0) * unit,
        light: 0.16 + 0.84 * turned.powf(1.7) * if off.abs() < 1.0 { 1.0 - 0.18 * off.abs() } else { 0.82 },
    })
}

impl Drum {
    pub fn new(count: usize) -> Self {
        Self { at: Follow::new(0.0, SNAPPY), count: count.max(1), hand: Swipe::default(), from: 0.0, speed: 0.0, dial: Dial::default() }
    }

    fn index(&self, at: f32) -> usize {
        (at.round() as i64).rem_euclid(self.count as i64) as usize
    }

    /// The one it stops at.
    pub fn target(&self) -> usize {
        self.index(self.at.target())
    }

    pub fn is_held(&self) -> bool {
        self.hand.is_held()
    }

    pub fn is_moving(&self) -> bool {
        self.at.is_moving() || self.speed.abs() > 0.05
    }

    /// Another number of tiles. The ones that were there keep their places.
    pub fn set_count(&mut self, count: usize) {
        if count != self.count {
            let round = (self.at.at() / self.count as f32).floor() * self.count as f32;
            let (at, to) = (self.at.at() - round, self.at.target() - round);
            self.count = count.max(1);
            self.at.snap(at);
            self.at.to(to);
            self.dial.rest(at);
        }
    }

    /// The shortest way.
    pub fn to(&mut self, index: usize) {
        self.at.to_with(self.near(index, self.at.at()), LANDS);
    }

    pub fn snap(&mut self, index: usize) {
        self.at.snap(self.near(index, self.at.at()));
        self.dial.rest(self.at.at());
    }

    /// It rolls in from a few tiles before.
    pub fn roll_in(&mut self, index: usize) {
        self.at.snap(index as f32 - 3.0);
        self.dial.rest(self.at.at());
        self.at.to_with(index as f32, Motion::Spring { response: 0.75, damping: 0.88 });
    }

    /// Round and round, and stops there. The later drums take longer.
    pub fn spin(&mut self, index: usize, order: usize) {
        let to = self.near(index, self.at.at() - SPINS - self.count as f32 / 2.0);
        self.at.to_with(to, Motion::EaseOut(0.62 + 0.14 * order as f32));
    }

    fn near(&self, index: usize, at: f32) -> f32 {
        let count = self.count as f32;
        index as f32 + ((at - index as f32) / count).round() * count
    }

    pub fn turn(&mut self, by: isize) -> usize {
        self.at.to_with(self.at.target().round() + by as f32, LANDS);
        self.target()
    }

    /// The one `by` tiles from where it stops.
    pub fn beside(&self, by: isize) -> usize {
        self.index(self.at.target().round() + by as f32)
    }

    pub fn step(&mut self, dt: f32) {
        let before = self.at.at();
        if !self.is_held() {
            self.at.step(dt);
            self.speed = if dt > 0.0 && self.at.is_moving() { (self.at.at() - before) / dt } else { 0.0 };
        }
    }

    /// A tick for every tile that went by since the last time.
    pub fn tick(&mut self, share: f32, cx: &App) {
        self.dial.turn(self.at.at(), share, cx);
    }

    /// 0 while every tile can be made out, 1 when they run into each other.
    pub fn blur(&self) -> f32 {
        freshcoat_ui::motion::smoothstep(9.0, 24.0, self.speed.abs())
    }

    // A hand --------------------------------------------------------------------------------------------------------

    pub fn press(&mut self, y: f32, now: f64) {
        self.from = self.at.at();
        self.hand.press([y, 0.0], 0.0, now);
        // It stops under the hand.
        self.at.snap(self.from);
    }

    /// The picture is another one, so the hand holds nothing any more.
    pub fn cancel(&mut self) {
        self.hand.cancel();
        let to = self.at.target();
        if to != to.round() {
            self.at.to_with(to.round(), LANDS);
        }
    }

    /// What is in the middle now, unless it goes by too fast.
    pub fn drag(&mut self, y: f32, unit: f32, now: f64) -> Option<usize> {
        let pull = self.hand.drag([y, 0.0], now);
        self.pulled(pull, true, unit, now)
    }

    /// Where it will stop.
    pub fn release(&mut self, unit: f32, now: f64) -> Option<usize> {
        let pull = self.hand.release(1000.0, now);
        if pull == Pull::None {
            self.at.to_with(self.at.at().round(), LANDS);
            return Some(self.target());
        }
        self.pulled(pull, true, unit, now)
    }

    pub fn scroll(&mut self, fingers: Fingers, by: [f32; 2], unit: f32, now: f64) -> Option<usize> {
        if fingers == Fingers::Down {
            self.from = self.at.at();
        }
        let was_held = self.is_held();
        let pull = self.hand.scroll(fingers, [by[1], by[0]], 1000.0, 0.0, now);
        self.pulled(pull, was_held || self.is_held(), unit, now)
    }

    pub fn wheel(&mut self, by: f32, unit: f32, now: f64) -> Option<usize> {
        let pull = self.hand.turn(by, now);
        self.pulled(pull, false, unit, now)
    }

    pub fn pause(&mut self, unit: f32, now: f64) -> Option<usize> {
        let pull = self.hand.pause(1000.0, now);
        self.pulled(pull, true, unit, now)
    }

    fn pulled(&mut self, pull: Pull, is_hand: bool, unit: f32, now: f64) -> Option<usize> {
        match pull {
            Pull::None => None,
            Pull::To([by, _]) => {
                self.at.snap(self.from - by / (PITCH * unit));
                self.speed = -self.hand.speed(now) / (PITCH * unit);
                (self.speed.abs() < FOLLOWS).then(|| self.index(self.at.at()))
            }
            Pull::Gone(way, _) if !is_hand => Some(self.turn(-way as isize)),
            Pull::Gone(_, speed) => {
                let speed = -speed / (PITCH * unit);
                let carried = (speed * CARRIES).clamp(-FURTHEST, FURTHEST);
                self.at.to_with((self.at.at() + carried).round(), LANDS);
                self.at.push(speed);
                Some(self.target())
            }
        }
    }

    // What is seen --------------------------------------------------------------------------------------------------

    /// From the outermost to the middle one, so that lies on top.
    pub fn seen(&self, unit: f32) -> Vec<Seen> {
        let at = self.at.at();
        let nearest = at.round() as i64;
        let tiles = (nearest - 4..=nearest + 4).filter_map(|tile| seen(self.index(tile as f32), tile as f32 - at, unit));
        let mut tiles: Vec<_> = tiles.collect();
        tiles.sort_by(|a, b| b.off.abs().total_cmp(&a.off.abs()));
        tiles
    }

    /// The tile at `down` points from the middle, and how many it is away from there.
    pub fn hit(&self, down: f32, unit: f32) -> Option<isize> {
        let at = self.at.at();
        let tiles = self.seen(unit);
        let hit = tiles.iter().rev().find(|seen| (down - seen.down).abs() <= seen.high / 2.0)?;
        Some(((at + hit.off).round() - self.at.target().round()) as isize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COUNT: usize = 18;

    fn rest(drum: &mut Drum) {
        for _ in 0..400 {
            drum.step(1.0 / 120.0);
        }
        assert!(!drum.is_moving());
    }

    /// A hand that pulls `by` points in so many events, 8 ms apart, and lets go.
    fn pulled(drum: &mut Drum, by: f32, steps: usize) -> (Vec<usize>, usize) {
        drum.press(400.0, 1.0);
        let mut now = 1.0;
        let on_the_way = (1..=steps).filter_map(|step| {
            now += 0.008;
            drum.drag(400.0 + by * step as f32 / steps as f32, 1.0, now)
        });
        let on_the_way = on_the_way.collect();
        (on_the_way, drum.release(1.0, now + 0.002).expect("a place"))
    }

    #[test]
    fn it_follows_a_slow_hand_tile_by_tile() {
        let mut drum = Drum::new(COUNT);
        let (mut on_the_way, end) = pulled(&mut drum, -2.0 * PITCH, 200);
        on_the_way.dedup();
        assert_eq!((on_the_way, end), (vec![0, 1, 2], 2));
        rest(&mut drum);
        assert_eq!(drum.target(), 2);
    }

    #[test]
    fn a_throw_goes_on_and_only_its_end_counts() {
        let mut drum = Drum::new(COUNT);
        let (on_the_way, end) = pulled(&mut drum, 3.0 * PITCH, 12);
        assert!(on_the_way.len() < 6, "{on_the_way:?}");
        // Down brings the ones before, round the beginning.
        assert!((COUNT - 13..COUNT - 3).contains(&end), "{end}");
        assert!(drum.is_moving());
        rest(&mut drum);
        assert_eq!(drum.target(), end);
    }

    #[test]
    fn a_wheel_turns_one_tile_at_a_time() {
        let mut drum = Drum::new(COUNT);
        assert_eq!(drum.wheel(-40.0, 1.0, 1.0), Some(1));
        assert_eq!(drum.wheel(-40.0, 1.0, 1.01), None);
        assert_eq!(drum.wheel(40.0, 1.0, 3.0), Some(0));
    }

    #[test]
    fn a_spin_goes_round_and_stops_where_it_should() {
        let mut drum = Drum::new(COUNT);
        for index in [5, 5, 17, 0] {
            let from = drum.at.at();
            drum.spin(index, 2);
            assert!((from - drum.at.target()).abs() >= SPINS && drum.target() == index);
            for _ in 0..8 {
                drum.step(1.0 / 120.0);
            }
            assert!(drum.blur() > 0.9);
            rest(&mut drum);
            assert_eq!((drum.target(), drum.blur()), (index, 0.0));
        }
        drum.to(16);
        assert!((drum.at.at() - drum.at.target()).abs() <= 2.0);
    }

    #[test]
    fn a_click_finds_the_tile_under_it() {
        let mut drum = Drum::new(COUNT);
        drum.snap(4);
        assert_eq!(drum.hit(0.0, 1.0), Some(0));
        assert_eq!(drum.hit(124.0, 1.0), Some(1));
        assert_eq!(drum.hit(-226.0, 1.0), Some(-2));
        assert_eq!(drum.hit(-226.0 * 1.3, 1.3), Some(-2));
        assert_eq!(drum.hit(500.0, 1.0), None);
        // Pressed while it turns, it stops at the next one.
        drum.spin(9, 0);
        drum.step(0.1);
        drum.press(3.0, 1.0);
        assert!(drum.release(1.0, 1.1).is_some());
        rest(&mut drum);
        assert_eq!(drum.hit(0.0, 1.0), Some(0));
    }

    #[test]
    fn it_looks_as_it_was_drawn() {
        let mut drum = Drum::new(COUNT);
        drum.snap(0);
        let seen = drum.seen(1.0);
        assert_eq!(seen.len(), 7);
        let at = |off: f32| *seen.iter().find(|seen| seen.off == off).expect("a tile");
        for (off, down, wide, high) in [(0.0, 0.0, 196.0, 122.0), (1.0, 125.0, 193.0, 110.0), (2.0, 226.0, 184.0, 78.0)] {
            let seen = at(off);
            assert!((seen.down - down).abs() < 1.5 && (seen.wide - wide).abs() < 1.5 && (seen.high - high).abs() < 2.0, "{seen:?}");
        }
        assert_eq!((at(-1.0).index, at(1.0).index, seen[6].off), (COUNT - 1, 1, 0.0));
        // None lies on another.
        assert!(at(1.0).down - at(1.0).high / 2.0 > 64.0 && at(2.0).down - at(2.0).high / 2.0 > at(1.0).down + at(1.0).high / 2.0);
    }

    #[test]
    fn more_tiles_leave_the_others_where_they_are() {
        let mut drum = Drum::new(22);
        drum.snap(21);
        drum.spin(3, 0);
        rest(&mut drum);
        drum.set_count(23);
        assert_eq!(drum.target(), 3);
        drum.to(22);
        assert_eq!(drum.target(), 22);
    }
}

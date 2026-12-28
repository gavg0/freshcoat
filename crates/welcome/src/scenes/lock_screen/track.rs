//! The lock on its track: where it lies, where the lock screen ends because of it, and how it gets to one of its ends.

use freshcoat_ui::{Follow, Motion, motion::smoothstep};

use crate::words::Scale;

/// At 1440 × 900 points: how high the track is, how much of it is left round the lock, and its middle from the lower edge.
const HIGH: f32 = 98.0;
const MARGIN: f32 = 5.0;
const UP: f32 = 232.0;

const SNAPS: Motion = Motion::Spring { response: 0.46, damping: 0.9 };
const JUMPS: Motion = Motion::EaseOut(0.2);
const SHOWS: Motion = Motion::Ease(1.5);
/// So long the lock goes on as fast as it was let go, when it is asked which end is nearer, in seconds.
const THROWN: f32 = 0.16;
/// Moved less than this it was a click, in points.
const MOVED: f32 = 5.0;
/// Seconds after which it unlocks by itself, and locks again.
const ITSELF: [f32; 2] = [1.5, 4.6];

/// Left, top, width, height in points.
pub fn room(scale: Scale) -> [f32; 4] {
    let high = (HIGH * scale.unit).max(56.0);
    [scale.side(), scale.height - UP * scale.unit - high / 2.0, scale.width - 2.0 * scale.side(), high]
}

/// How large the lock is.
pub fn knob(scale: Scale) -> f32 {
    room(scale)[3] - 2.0 * MARGIN * scale.unit
}

/// Where the middle of the lock can be.
fn ends(scale: Scale) -> [f32; 2] {
    let [left, _, wide, high] = room(scale);
    [left + high / 2.0, left + wide - high / 2.0]
}

struct Held {
    from: [f32; 2],
    /// How far the hand is beside the middle of the lock.
    beside: f32,
    has_moved: bool,
    /// Shares a second.
    speed: f32,
    last: f32,
}

/// 0 is unlocked, 1 locked.
pub struct Track {
    at: Follow,
    held: Option<Held>,
    /// Seconds, and how often it has turned by itself. None: somebody has touched it.
    itself: Option<(f32, usize)>,
}

impl Default for Track {
    fn default() -> Self {
        Self { at: Follow::new(1.0, SNAPS), held: None, itself: Some((0.0, 0)) }
    }
}

impl Track {
    /// How far it is locked.
    pub fn locked(&self) -> f32 {
        self.at.at().clamp(0.0, 1.0)
    }

    pub fn is_held(&self) -> bool {
        self.held.is_some()
    }

    pub fn is_moving(&self) -> bool {
        self.at.is_moving()
    }

    /// The middle of the lock.
    pub fn x(&self, scale: Scale) -> f32 {
        let [from, to] = ends(scale);
        from + (to - from) * self.locked()
    }

    /// Where the lock screen ends. In the middle that is the lock, and it reaches the edges of the window with the ends of the track.
    pub fn edge(&self, scale: Scale) -> f32 {
        let [from, to] = ends(scale);
        let at = self.locked();
        self.x(scale) + (scale.width - to) * smoothstep(0.84, 1.0, at) - from * (1.0 - smoothstep(0.0, 0.16, at))
    }

    /// Whether a press there takes hold of it: the track, or the edge over it.
    pub fn takes(&self, at: [f32; 2], scale: Scale) -> bool {
        let [left, top, wide, high] = room(scale);
        let is_on = (left..left + wide).contains(&at[0]) && (top..top + high).contains(&at[1]);
        is_on || (at[0] - self.edge(scale)).abs() < 14.0 && at[1] < top
    }

    pub fn take(&mut self, at: [f32; 2], scale: Scale) {
        self.itself = None;
        let x = self.x(scale);
        let is_on = (at[0] - x).abs() < knob(scale) / 2.0 || (at[0] - self.edge(scale)).abs() < 14.0;
        let beside = if is_on { at[0] - x } else { 0.0 };
        self.held = Some(Held { from: at, beside, has_moved: false, speed: 0.0, last: self.locked() });
        self.at = Follow::new(self.locked(), JUMPS);
    }

    pub fn pull(&mut self, at: [f32; 2], scale: Scale) {
        let Some(held) = &mut self.held else { return };
        held.has_moved |= (at[0] - held.from[0]).hypot(at[1] - held.from[1]) > MOVED;
        if held.has_moved {
            let [from, to] = ends(scale);
            let at = ((at[0] - held.beside - from) / (to - from)).clamp(0.0, 1.0);
            // The first step may be a long one, when it was pressed beside the lock.
            if (at - self.at.at()).abs() < 0.12 { self.at.snap(at) } else { self.at.to(at) }
        }
    }

    /// To the nearer end, or if it was only clicked, to the other one.
    pub fn let_go(&mut self) {
        let Some(held) = self.held.take() else { return };
        let at = self.locked();
        let is_locked = if held.has_moved { at + held.speed * THROWN > 0.5 } else { at < 0.5 };
        let mut next = Follow::new(at, SNAPS);
        next.to(f32::from(is_locked));
        if held.has_moved {
            next.push(held.speed);
        }
        self.at = next;
    }

    pub fn step(&mut self, dt: f32, is_on: bool) {
        if let Some((since, turns)) = self.itself.as_mut().filter(|_| is_on) {
            *since += dt;
            if ITSELF.get(*turns).is_some_and(|at| *since >= *at) {
                *turns += 1;
                self.at.to_with(f32::from(*turns == ITSELF.len()), SHOWS);
            }
            if *turns == ITSELF.len() {
                self.itself = None;
            }
        }
        self.at.step(dt);
        let now = self.locked();
        if let Some(held) = self.held.as_mut().filter(|_| dt > 0.0) {
            held.speed += ((now - held.last) / dt - held.speed) * (1.0 - (-dt / 0.04).exp());
            held.last = now;
        }
    }

    pub fn goes_on(&self) -> bool {
        self.itself.is_some() || self.is_held() || self.is_moving()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCALE: Scale = Scale { width: 1440.0, height: 900.0, unit: 1.0 };

    fn run(track: &mut Track, seconds: f32) {
        (0..(seconds * 120.0) as usize).for_each(|_| track.step(1.0 / 120.0, true));
    }

    #[test]
    fn it_unlocks_and_locks_again_once() {
        let mut track = Track::default();
        run(&mut track, 1.0);
        assert_eq!(track.locked(), 1.0);
        run(&mut track, 2.4);
        assert_eq!(track.locked(), 0.0);
        run(&mut track, 3.0);
        assert!(track.locked() == 1.0 && !track.goes_on());
        run(&mut track, 20.0);
        assert_eq!(track.locked(), 1.0);
    }

    #[test]
    fn let_go_it_goes_to_the_nearer_end_and_a_throw_carries_it_on() {
        for (to, fast, locked) in [(500.0, false, 0.0), (900.0, false, 1.0), (1000.0, true, 0.0)] {
            let mut track = Track::default();
            track.take([track.x(SCALE), 668.0], SCALE);
            let frames = if fast { 8 } else { 90 };
            for frame in 1..=frames {
                track.pull([1327.0 + (to - 1327.0) * frame as f32 / frames as f32, 668.0], SCALE);
                track.step(1.0 / 120.0, true);
            }
            assert!((track.x(SCALE) - to).abs() < 1.0, "it stays under the hand");
            if !fast {
                (0..30).for_each(|_| track.step(1.0 / 120.0, true));
            }
            track.let_go();
            run(&mut track, 2.0);
            assert_eq!(track.locked(), locked, "{to}");
        }
    }

    #[test]
    fn a_click_turns_it() {
        let mut track = Track::default();
        for locked in [0.0, 1.0, 0.0] {
            track.take([700.0, 668.0], SCALE);
            track.step(1.0 / 60.0, true);
            track.let_go();
            run(&mut track, 2.0);
            assert_eq!(track.locked(), locked);
        }
    }

    #[test]
    fn the_edge_goes_from_one_side_of_the_window_to_the_other_and_never_back() {
        for (width, height) in [(900.0, 600.0), (1440.0, 900.0), (2560.0, 1080.0)] {
            let scale = Scale::new(width, height);
            let mut track = Track::default();
            let edges: Vec<f32> = (0..=200)
                .map(|step| {
                    track.at.snap(step as f32 / 200.0);
                    track.edge(scale)
                })
                .collect();
            assert!(edges[0].abs() < 0.01 && (edges[200] - width).abs() < 0.01 && edges.is_sorted(), "{width}");
            let [_, top, _, high] = room(scale);
            // Two rows of words lie under it.
            assert!(top + high + 8.0 < height - scale.foot() - 2.0 * (scale.line() * 1.38), "{width}");
        }
    }
}

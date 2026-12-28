//! Where everything lies on the sun's arc, on the ring, and on the way from one to the other: the arc is a ring that is cut open
//! at its lowest point and laid out over the window.

use std::f32::consts::{PI, TAU};

use freshcoat_ui::{motion::lerp, poster_width};

use super::{TITLE, view::switch_high};
use crate::{
    desk::menu_bar::HIGH,
    press,
    words::{Scale, WIDTH},
};

/// At 1440 points.
const OUTER: f32 = 256.0;
/// Of the outer radius.
const INNER: f32 = 0.625;
/// The handle's middle is so far outside the ring, and half of it with some air.
const HANDLE: f32 = 12.0;
const HALF: f32 = 38.0;
const GAP: f32 = 5.0;
/// Of a light's picture on the arc.
const SMALL: [f32; 2] = [124.0, 78.0];
/// So much further out is the picture that is up.
const LIFTS: f32 = 16.0;

#[derive(Clone, Copy, Debug)]
pub struct Path {
    pub scale: Scale,
    /// 0 is the arc, 1 the ring.
    pub round: f32,
    /// The ring's radius: as large as the title leaves room for, with the handle anywhere on it.
    outer: f32,
}

/// Something on the path: its middle in points, its size, how it is turned, and how far it is bent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub at: [f32; 2],
    pub size: [f32; 2],
    pub turn: f32,
    pub curve: f32,
}

fn between(from: [f32; 2], to: [f32; 2], t: f32) -> [f32; 2] {
    [lerp(from[0], to[0], t), lerp(from[1], to[1], t)]
}

/// The ring touches the lines on the right and at the bottom. With the title's corner at 0 those are `right` and `foot`, and its
/// middle is (right - r, foot - r). That has to be r and the handle away from the corner.
fn largest(right: f32, foot: f32) -> f32 {
    let handle = HANDLE + HALF;
    let sum = right + foot + handle;
    sum - (sum * sum - (right * right + foot * foot - handle * handle)).max(0.0).sqrt()
}

impl Path {
    pub fn new(scale: Scale, round: f32) -> Self {
        let ([right, foot], unit) = (Self::corner(scale), scale.unit);
        let title = [scale.side() + poster_width(TITLE[1], scale.poster(2), WIDTH), scale.below(2, HIGH)];
        Self { scale, round, outer: largest((right - title[0]) / unit, (foot - title[1]) / unit).min(OUTER) }
    }

    /// The lines the ring touches.
    fn corner(scale: Scale) -> [f32; 2] {
        // Its lowest picture stays over the main button.
        let button = scale.beside_line(press::HIGH) + press::HIGH + 10.0;
        [scale.width - scale.side(), scale.height - (96.0 * scale.unit).max(button)]
    }

    fn inside(&self) -> f32 {
        self.outer * INNER
    }

    fn between(&self) -> f32 {
        (self.outer + self.inside()) / 2.0
    }

    /// The two ends of the arc and how high it is.
    fn ends(&self) -> [f32; 2] {
        [self.scale.side() + 6.0 * self.scale.unit, self.scale.width - self.scale.side() - 8.0 * self.scale.unit]
    }

    pub fn arc(&self, along: f32) -> [f32; 2] {
        let [left, right] = self.ends();
        // In a small window the switch is larger than its share, and the time over the sun has to pass below it.
        let lower = 3.5 * (switch_high(self.scale) - 50.0 * self.scale.unit);
        let (top, foot) = (0.47 * self.scale.height + lower, self.scale.height - 176.0 * self.scale.unit);
        [lerp(left, right, along), lerp(top, foot, (2.0 * along - 1.0).powi(2))]
    }

    /// Where on the arc the pointer is nearest.
    pub fn along(&self, x: f32) -> f32 {
        let [left, right] = self.ends();
        ((x - left) / (right - left)).clamp(0.0, 1.0)
    }

    pub fn middle(&self) -> [f32; 2] {
        Self::corner(self.scale).map(|line| line - self.outer * self.scale.unit)
    }

    pub fn inner(&self) -> f32 {
        self.inside() * self.scale.unit
    }

    /// `phase` 0..1 from the top, clockwise.
    fn ring(&self, phase: f32, radius: f32) -> [f32; 2] {
        let ([x, y], angle) = (self.middle(), phase * TAU);
        [x + radius * self.scale.unit * angle.sin(), y - radius * self.scale.unit * angle.cos()]
    }

    pub fn phase(&self, at: [f32; 2]) -> f32 {
        let [x, y] = self.middle();
        ((at[0] - x).atan2(y - at[1]) / TAU).rem_euclid(1.0)
    }

    /// The place on the arc a place on the ring comes from.
    pub fn unrolled(phase: f32) -> f32 {
        (phase + 0.5).rem_euclid(1.0)
    }

    /// A point of the dotted line.
    pub fn line(&self, along: f32) -> [f32; 2] {
        between(self.arc(along), self.ring(along + 0.5, self.between()), self.round)
    }

    /// The handle: the sun on its arc, or the end of the hand.
    pub fn handle(&self, along: f32, phase: f32) -> [f32; 2] {
        between(self.arc(along), self.ring(phase, self.outer + HANDLE), self.round)
    }

    /// One of the lights. Where the ring closes it has become a part of it.
    pub fn light(&self, along: f32) -> Spot {
        let turn = (along - 0.5) * TAU;
        let small = SMALL.map(|side| side * self.scale.unit);
        let radius = self.between() * self.scale.unit;
        Spot { at: self.line(along), size: between(small, [radius * TAU / 10.0, small[1]], self.round), ..self.bent(turn) }
    }

    fn bent(&self, turn: f32) -> Spot {
        let curve = self.round.powi(2) / (self.between() * self.scale.unit);
        Spot { at: [0.0; 2], size: [0.0; 2], turn: turn * self.round, curve }
    }

    /// A picture of the ring that reaches from one phase to another. `lift` is 1 for the one that is up. Before the ring is
    /// closed they lie on the line as small as beads.
    pub fn piece(&self, from: f32, to: f32, lift: f32) -> Spot {
        let (unit, middle) = (self.scale.unit, (from + to) / 2.0);
        let high = self.outer - self.inside() + LIFTS * lift;
        let away = self.between() + LIFTS * lift / 2.0;
        // Further out a piece of the same angle is wider.
        let wide = ((to - from) * TAU * away - GAP).max(0.0);
        let along = Self::unrolled(middle);
        let angle = (middle * TAU + PI).rem_euclid(TAU) - PI;
        let grown = self.round;
        Spot {
            at: between(self.arc(along), self.ring(middle, away), self.round),
            size: [wide * unit * grown, high * unit * grown],
            turn: angle * self.round,
            curve: self.round.powi(2) / (away * unit),
        }
    }

    /// The dotted line without what lies on it.
    pub fn dots(&self, clear: &[Spot], handle: [f32; 2], radius: f32) -> Vec<[f32; 2]> {
        let count = 100;
        let is_free = |at: &[f32; 2]| {
            let near = |spot: &Spot| {
                (at[0] - spot.at[0]).abs() < spot.size[0] / 2.0 + 5.0 && (at[1] - spot.at[1]).abs() < spot.size[1] / 2.0 + 5.0
            };
            (at[0] - handle[0]).hypot(at[1] - handle[1]) > radius + 5.0 && !clear.iter().any(near)
        };
        (0..=count).map(|index| self.line(index as f32 / count as f32)).filter(is_free).collect()
    }

    /// Whether a press there takes hold of the sun's way or of the ring.
    pub fn holds(&self, at: [f32; 2], handle: [f32; 2]) -> bool {
        let unit = self.scale.unit;
        if (at[0] - handle[0]).hypot(at[1] - handle[1]) < 60.0 * unit {
            return true;
        }
        if self.round > 0.5 {
            let [x, y] = self.middle();
            let away = (at[0] - x).hypot(at[1] - y) / unit;
            return (self.inside() - 6.0..self.outer + 40.0).contains(&away);
        }
        let along = self.along(at[0]);
        (self.arc(along)[1] - at[1]).abs() < 52.0 * unit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: [(f32, f32); 4] = [(900.0, 600.0), (1440.0, 900.0), (1728.0, 1080.0), (2560.0, 1080.0)];

    fn path(size: (f32, f32), round: f32) -> Path {
        Path::new(Scale::new(size.0, size.1), round)
    }

    #[test]
    fn everything_lies_in_the_window_and_over_the_button() {
        for size in SIZES {
            let (arc, ring) = (path(size, 0.0), path(size, 1.0));
            for step in 0..=60 {
                let part = step as f32 / 60.0;
                for [x, y] in [arc.handle(part, 0.0), ring.handle(0.0, part)] {
                    assert!(x > 20.0 && x < size.0 - 20.0 && y > 60.0 && y < size.1 - 40.0, "{size:?} {part}: {x} {y}");
                }
                let [_, y] = ring.ring(part, ring.outer);
                assert!(y < size.1 - arc.scale.beside_line(press::HIGH) - press::HIGH, "{size:?}");
            }
        }
    }

    #[test]
    fn neither_the_ring_nor_its_handle_touches_the_title() {
        for (width, height) in
            [(900.0, 600.0), (1024.0, 700.0), (1280.0, 720.0), (1440.0, 900.0), (1512.0, 945.0), (1728.0, 1080.0), (2560.0, 1440.0)]
        {
            let ring = path((width, height), 1.0);
            let (scale, [x, y]) = (ring.scale, ring.middle());
            let right = scale.side() + poster_width(TITLE[1], scale.poster(2), WIDTH);
            let away = (x - right).max(0.0).hypot(y - scale.below(2, HIGH));
            assert!(away > (ring.outer + HANDLE + 32.0) * scale.unit, "{width}x{height}: {away} {}", ring.outer);
            assert!(ring.outer > 200.0, "{width}x{height}: {}", ring.outer);
        }
    }

    #[test]
    fn a_place_leads_back_to_itself() {
        for size in SIZES {
            for step in 1..40 {
                let part = step as f32 / 40.0;
                let (arc, ring) = (path(size, 0.0), path(size, 1.0));
                assert!((arc.along(arc.arc(part)[0]) - part).abs() < 1e-3);
                assert!((ring.phase(ring.ring(part, ring.outer)) - part).abs() < 1e-3);
                assert!(arc.holds(arc.arc(part), [0.0; 2]) && ring.holds(ring.ring(part, ring.between()), [0.0; 2]));
            }
            let ring = path(size, 1.0);
            assert!(!ring.holds(ring.middle(), [0.0; 2]));
        }
    }

    #[test]
    fn neighbours_leave_a_gap_and_never_overlap() {
        let ring = path((1440.0, 900.0), 1.0);
        for count in [4, 7, 12, 24] {
            let part = 1.0 / count as f32;
            let wide = ring.piece(0.0, part, 0.0).size[0];
            assert!(wide < part * TAU * ring.between() && wide > part * TAU * ring.between() - 8.0, "{count}");
        }
    }
}

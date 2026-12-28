//! Random numbers made the way Swift's standard library makes them. A seed always gives the same picture, so this stays as
//! it is.

use std::ops::{Range, RangeInclusive};

pub trait RandomNumberGenerator {
    fn next(&mut self) -> u64;

    /// `next(upperBound:)` for 64 bits. `bound` is at least 1.
    fn below(&mut self, bound: u64) -> u64 {
        let bound = bound.max(1);
        let mut wide = u128::from(self.next()) * u128::from(bound);
        if (wide as u64) < bound {
            let limit = bound.wrapping_neg() % bound;
            while (wide as u64) < limit {
                wide = u128::from(self.next()) * u128::from(bound);
            }
        }
        (wide >> 64) as u64
    }

    /// The same for 32 bits, which takes the low half of every number.
    fn below32(&mut self, bound: u32) -> u32 {
        let bound = bound.max(1);
        let mut wide = u64::from(self.next() as u32) * u64::from(bound);
        if (wide as u32) < bound {
            let limit = bound.wrapping_neg() % bound;
            while (wide as u32) < limit {
                wide = u64::from(self.next() as u32) * u64::from(bound);
            }
        }
        (wide >> 32) as u32
    }

    /// `Int.random(in:)`
    fn int(&mut self, range: RangeInclusive<i64>) -> i64 {
        let span = (range.end() - range.start()).max(0) as u64;
        range.start() + self.below(span + 1) as i64
    }

    /// `Bool.random()`
    fn flag(&mut self) -> bool {
        (self.next() >> 17) & 1 == 0
    }

    /// `Float.random(in: a...b)`
    fn float(&mut self, range: RangeInclusive<f32>) -> f32 {
        const STEPS: u32 = 1 << 24;
        let step = self.below32(STEPS + 1);
        if step == STEPS {
            return *range.end();
        }
        (range.end() - range.start()) * (step as f32 * (f32::EPSILON / 2.0)) + range.start()
    }

    /// `Float.random(in: a..<b)`
    fn float_below(&mut self, range: Range<f32>) -> f32 {
        // An empty range would never end.
        for _ in 0..64 {
            let step = self.next() as u32 & ((1 << 24) - 1);
            let value = (range.end - range.start) * (step as f32 * (f32::EPSILON / 2.0)) + range.start;
            if value != range.end {
                return value;
            }
        }
        range.start
    }

    /// `randomElement()`
    fn element<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        if items.is_empty() { None } else { items.get(self.below(items.len() as u64) as usize) }
    }

    /// `shuffled()`
    fn shuffled<T: Clone>(&mut self, items: &[T]) -> Vec<T> {
        let mut items = items.to_vec();
        for index in 0..items.len().saturating_sub(1) {
            let other = index + self.below((items.len() - index) as u64) as usize;
            items.swap(index, other);
        }
        items
    }
}

/// Small seeded generator, so a shuffle can be repeated in tests.
#[derive(Clone, Debug)]
pub struct Dice {
    state: u64,
}

impl Dice {
    pub fn new(seed: u64) -> Self {
        Self { state: seed.wrapping_add(0x9E37_79B9_7F4A_7C15) }
    }

    /// A seed nobody knows.
    pub fn fresh() -> Self {
        Self::new(SystemRandom.next())
    }
}

impl RandomNumberGenerator for Dice {
    fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

/// `SystemRandomNumberGenerator`
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemRandom;

impl RandomNumberGenerator for SystemRandom {
    fn next(&mut self) -> u64 {
        // The first half of a v4 UUID has four fixed bits, the two halves together have none in the same place.
        let (high, low) = uuid::Uuid::new_v4().as_u64_pair();
        high ^ low
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Printed by Swift 6.4 with the same generator, in this order.
    #[test]
    fn numbers_come_out_as_in_swift() {
        let mut dice = Dice::new(42);
        let closed: Vec<u32> = (0..6).map(|_| dice.float(0.0..=1.0).to_bits()).collect();
        assert_eq!(closed, [1060267761, 1033403640, 1030008368, 1041309840, 1047659372, 1049259738]);
        let open: Vec<u32> = (0..6).map(|_| dice.float_below(0.0..27.3).to_bits()).collect();
        assert_eq!(open, [1099363288, 1087493888, 1096383949, 1092317370, 1075334519, 1087669540]);
        let shifted: Vec<u32> = (0..6).map(|_| dice.float(-4.25..=19.5).to_bits()).collect();
        assert_eq!(shifted, [1075515832, 3229532453, 1077678452, 1100128335, 1100280504, 1075800054]);
        assert_eq!((0..10).map(|_| dice.int(0..=6)).collect::<Vec<_>>(), [4, 6, 0, 4, 4, 0, 1, 5, 5, 6]);
        assert_eq!((0..10).map(|_| dice.int(12..=24)).collect::<Vec<_>>(), [21, 22, 22, 20, 22, 20, 16, 12, 15, 21]);
        let flags: Vec<i32> = (0..20).map(|_| i32::from(dice.flag())).collect();
        assert_eq!(flags, [0, 1, 0, 0, 1, 1, 1, 1, 0, 1, 1, 1, 1, 1, 0, 1, 1, 0, 1, 1]);
        assert_eq!(dice.shuffled(&(0..12).collect::<Vec<_>>()), [0, 3, 11, 8, 4, 7, 9, 2, 6, 5, 1, 10]);
        let picked: Vec<&str> = (0..6).filter_map(|_| dice.element(&["a", "b", "c", "d", "e"]).copied()).collect();
        assert_eq!(picked, ["e", "d", "a", "e", "d", "e"]);
        assert_eq!(dice.next(), 1825761526605736495);
    }
}

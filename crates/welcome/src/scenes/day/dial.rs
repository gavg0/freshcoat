//! The ring of pictures for a rhythm: how many there are in it, and how long it takes to go round once.

use freshcoat_kit::IntervalSetup;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dial {
    /// Minutes for a picture.
    pub step: i64,
    pub count: usize,
}

impl Dial {
    pub fn new(setup: &IntervalSetup) -> Self {
        let step = setup.minutes;
        let count = match step {
            ..=15 => 12,
            // Half a day, so the hand stands as on a clock.
            30 => 24,
            60 => 12,
            120..=360 => (1440 / step) as usize,
            480 => 6,
            720 => 14,
            1440 | 2880 => 7,
            _ => 4,
        };
        Self { step, count }
    }

    /// Minutes for all of them.
    pub fn span(&self) -> f32 {
        (self.step * self.count as i64) as f32
    }

    /// Where the hand stands, 0..1 from the top. Minutes are counted from this morning's midnight, so a week begins today.
    pub fn phase(&self, minutes: f32) -> f32 {
        (minutes / self.span()).rem_euclid(1.0)
    }

    /// The picture that is up.
    pub fn index(&self, minutes: f32) -> usize {
        ((self.phase(minutes) * self.count as f32) as usize).min(self.count - 1)
    }

    /// When the next one comes.
    pub fn next(&self, minutes: f32) -> f32 {
        let step = self.step as f32;
        ((minutes / step).floor() + 1.0) * step
    }

    pub fn has_days(&self) -> bool {
        self.step >= 1440
    }

    /// "This ring is half a day."
    pub fn says(&self) -> String {
        let minutes = self.step * self.count as i64;
        let span = match minutes {
            60 => "one hour".to_owned(),
            720 => "half a day".to_owned(),
            1440 => "one day".to_owned(),
            10080 => "one week".to_owned(),
            minutes if minutes < 1440 => format!("{} hours", minutes / 60),
            minutes if minutes % 10080 == 0 => format!("{} weeks", minutes / 10080),
            minutes => format!("{} days", minutes / 1440),
        };
        format!("The ring is {span}")
    }
}

/// How far to go from one place on a ring to another, the shorter way round.
pub fn way(from: f32, to: f32) -> f32 {
    (to - from + 0.5).rem_euclid(1.0) - 0.5
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dials() -> impl Iterator<Item = Dial> {
        IntervalSetup::STEPS.into_iter().map(|step| Dial::new(&IntervalSetup::new(step)))
    }

    #[test]
    fn every_rhythm_has_a_ring_of_a_plain_time() {
        let said: Vec<String> = dials().map(|dial| format!("{} {}", dial.count, dial.says().replace("The ring is ", ""))).collect();
        let all = [
            "12 one hour",
            "12 2 hours",
            "12 3 hours",
            "24 half a day",
            "12 half a day",
            "12 one day",
            "8 one day",
            "6 one day",
            "4 one day",
            "6 2 days",
            "14 one week",
            "7 one week",
            "7 2 weeks",
            "4 4 weeks",
        ];
        assert_eq!(said, all);
        assert!(dials().all(|dial| (4..=24).contains(&dial.count)));
    }

    #[test]
    fn the_hand_and_the_next_picture_agree() {
        for dial in dials() {
            for quarter in 0..4000 {
                let minutes = quarter as f32 * 15.0 + 0.5;
                let next = dial.next(minutes);
                assert!(next > minutes && next - minutes <= dial.step as f32);
                assert_eq!(dial.index(next + 0.5), (dial.index(minutes) + 1) % dial.count, "{dial:?} at {minutes}");
            }
        }
        let half_hours = Dial::new(&IntervalSetup::new(30));
        assert_eq!(half_hours.next(18.0 * 60.0 + 40.0), 19.0 * 60.0);
        assert!((half_hours.phase(18.0 * 60.0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn it_goes_the_shorter_way_round() {
        assert!((way(0.95, 0.05) - 0.1).abs() < 1e-6 && (way(0.05, 0.95) + 0.1).abs() < 1e-6);
        assert!((way(0.2, 0.4) - 0.2).abs() < 1e-6);
    }
}

//! A day with the sun where this Mac is: when each light begins, and where that lies on the sun's way.

use freshcoat_kit::{Date, Schedule, SunLight, SunSetup, seconds_between};
use freshcoat_ui::motion::lerp;

/// Where the first and the last light lie on the way, from its ends. All six are as far from each other, though in winter some
/// come close: the times between them run faster or slower.
const EDGE: f32 = 0.06;
const APART: f32 = (1.0 - 2.0 * EDGE) / 5.0;
/// How long the day begins before the first light and goes on after the last one, in minutes.
const BEFORE: f32 = 50.0;
const AFTER: f32 = 80.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Sunlit {
    /// Minutes since midnight.
    starts: [f32; 6],
}

impl Sunlit {
    pub fn new(schedule: &Schedule, now: Date) -> Self {
        let midnight = schedule.midnight(now);
        let starts = schedule.lights(&SunSetup::default(), now).map(|span| (seconds_between(midnight, span.start) / 60.0) as f32);
        Self::of(starts)
    }

    fn of(mut starts: [f32; 6]) -> Self {
        // Far in the north they can be anywhere, and a clock never runs backwards.
        let mut least = 0.0;
        for start in &mut starts {
            *start = start.clamp(least, 1439.0);
            least = (*start + 1.0).min(1439.0);
        }
        Self { starts }
    }

    pub fn start(&self, index: usize) -> f32 {
        self.starts[index]
    }

    pub fn place(index: usize) -> f32 {
        EDGE + APART * index as f32
    }

    /// The time at a place on the way.
    pub fn minutes(&self, at: f32) -> f32 {
        let at = at.clamp(0.0, 1.0);
        let along = (at - EDGE) / APART;
        if along < 0.0 {
            return (self.starts[0] + BEFORE * along * APART / EDGE).max(0.0);
        }
        let index = (along as usize).min(5);
        let part = along - index as f32;
        if index == 5 {
            return (self.starts[5] + AFTER * part * APART / EDGE).min(1439.0);
        }
        lerp(self.starts[index], self.starts[index + 1], part)
    }

    /// Where a time lies on the way, at one of its ends if the way doesn't go that far.
    pub fn at(&self, minutes: f32) -> f32 {
        let minutes = minutes.rem_euclid(1440.0);
        let Some(index) = self.starts.iter().rposition(|start| *start <= minutes) else {
            return (EDGE - EDGE * (self.starts[0] - minutes) / BEFORE).max(0.0);
        };
        if index == 5 {
            return (1.0 - EDGE + EDGE * (minutes - self.starts[5]) / AFTER).min(1.0);
        }
        let (from, to) = (self.starts[index], self.starts[index + 1]);
        Self::place(index) + APART * (minutes - from) / (to - from).max(0.01)
    }

    /// The light the sun is in there. Before the first one it is still night.
    pub fn light(at: f32) -> SunLight {
        let along = (at - EDGE) / APART;
        if along < -1e-4 { SunLight::Night } else { SunLight::ALL[((along + 1e-4) as usize).min(5)] }
    }
}

#[cfg(test)]
mod tests {
    use freshcoat_kit::Place;

    use super::*;

    const WINTER: [f32; 6] = [459.0, 523.0, 648.0, 850.0, 945.0, 1035.0];

    #[test]
    fn a_time_and_its_place_lead_to_each_other() {
        let day = Sunlit::of(WINTER);
        let mut before = -1.0;
        for step in 0..=200 {
            let at = step as f32 / 200.0;
            let minutes = day.minutes(at);
            assert!(minutes > before && (day.at(minutes) - at).abs() < 0.002, "{at}: {minutes}");
            before = minutes;
        }
        for (index, start) in WINTER.into_iter().enumerate() {
            assert!((day.minutes(Sunlit::place(index)) - start).abs() < 0.01);
        }
        assert_eq!((day.at(100.0), day.at(1400.0)), (0.0, 1.0));
    }

    #[test]
    fn each_light_begins_at_its_picture() {
        assert_eq!(Sunlit::light(0.0), SunLight::Night);
        for (index, light) in SunLight::ALL.into_iter().enumerate() {
            assert_eq!((Sunlit::light(Sunlit::place(index)), Sunlit::light(Sunlit::place(index) + 0.1)), (light, light));
        }
        assert_eq!(Sunlit::light(1.0), SunLight::Night);
    }

    #[test]
    fn it_runs_forward_wherever_the_mac_is() {
        for (name, latitude) in [("Oslo", 59.9), ("Tromsø", 69.6), ("Quito", -0.2), ("Pole", 90.0)] {
            for month in 0..12 {
                let now = Date::constant(1_798_286_400 + month * 30 * 86_400, 0);
                let day = Sunlit::new(&Schedule::local(Place::new(name, latitude, 10.0)), now);
                let times: Vec<f32> = (0..=100).map(|step| day.minutes(step as f32 / 100.0)).collect();
                assert!(times.windows(2).all(|two| two[0] <= two[1]) && times[0] >= 0.0 && times[100] < 1440.0, "{name} {month}");
            }
        }
    }
}

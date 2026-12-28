//! How large the frames of a picture that moves are drawn, and when each of them is due.

use std::time::{Duration, Instant};

use freshcoat_kit::PixelSize;
use freshcoat_render::{LivePicture, Quality};

/// One way to draw a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Step {
    pub size: PixelSize,
    pub quality: Quality,
}

impl Step {
    /// Pixels the GPU has to work out.
    fn work(self) -> f64 {
        let pixels = f64::from(self.size.width) * f64::from(self.size.height);
        if self.quality == Quality::Full { pixels * 4.0 } else { pixels }
    }
}

/// Finds the best way to draw that still keeps the pace on this Mac. It starts with a guess from a small frame, and then goes by
/// what the frames really took.
#[derive(Debug)]
pub(super) struct Pace {
    pub place: PixelSize,
    /// From the smallest to the one that looks exactly like the still.
    steps: Vec<Step>,
    at: usize,
    /// Seconds from one frame to the next.
    interval: f64,
    /// Seconds each of the last frames took, since the step before.
    took: Vec<f64>,
    /// What one takes, as far as known.
    cost: f64,
    /// So many rounds have to go by before a larger step is tried. More each time one turned out to be too much.
    patience: u32,
    rounds: u32,
    /// And so many in which no smaller one is tried.
    stays: u32,
    /// What a frame took before the last step down, until it is known whether that helped.
    before: Option<f64>,
}

/// Shares of the place's sides, for pictures too much work at its own size.
const SMALLER: [f64; 4] = [0.5, 0.62, 0.78, 1.0];
/// A frame may take this share of the time until the next one: the rest belongs to the page and to everybody else.
const BUDGET: f64 = 0.5;
/// Beyond this frames come late now and then.
const TOO_MUCH: f64 = 0.8;
/// So many frames are looked at together. One alone says little: another program may have had the GPU.
const ROUND: usize = 15;
const PATIENCE: u32 = 3;

impl Pace {
    /// `is_drawn`: Freshcoat draws the frames, and with twice the pixels they are as smooth as the still.
    pub fn new(place: PixelSize, interval: f64, is_drawn: bool) -> Self {
        let side = |side: u32, share: f64| ((f64::from(side) * share).round() as u32).max(1);
        let shrunk = SMALLER.map(|share| PixelSize::new(side(place.width, share), side(place.height, share)));
        // Smaller than the drafts of a drag nothing is a picture any more. Rather a few frames less then.
        let least = LivePicture::draft_size(place);
        let sizes = std::iter::once(least).chain(shrunk.into_iter().filter(|size| size.width > least.width));
        let mut steps: Vec<Step> = sizes.map(|size| Step { size, quality: Quality::Draft }).collect();
        if is_drawn {
            steps.push(Step { size: place, quality: Quality::Full });
        }
        let at = steps.len() - 1;
        Self { place, steps, at, interval, took: Vec::new(), cost: 0.0, patience: PATIENCE, rounds: 0, stays: 0, before: None }
    }

    pub fn step(&self) -> Step {
        self.steps[self.at]
    }

    pub fn cost(&self) -> f64 {
        self.cost
    }

    /// For the first frames, which nobody sees.
    pub fn begin_small(&mut self) {
        self.at = 0;
    }

    /// After such a frame took so long: whether the next larger one, which is chosen now, is worth a try. Otherwise this is the
    /// one to stay with.
    pub fn climb(&mut self, took: Duration) -> bool {
        let took = took.as_secs_f64();
        if took > self.interval * BUDGET && self.at > 0 {
            self.go(self.at - 1);
            return false;
        }
        self.cost = took;
        // Small frames look dearer than they are, so this may be more than there is time for.
        let goes_on = self.at + 1 < self.steps.len() && self.expected(self.at + 1) <= self.interval;
        if goes_on {
            self.go(self.at + 1);
        }
        goes_on
    }

    /// After every frame that was shown.
    pub fn took(&mut self, took: Duration) {
        self.took.push(took.as_secs_f64());
        if self.took.len() < ROUND {
            return;
        }
        self.took.sort_unstable_by(f64::total_cmp);
        self.cost = self.took[ROUND / 2];
        self.took.clear();
        self.rounds += 1;
        if let Some(before) = self.before.take()
            && self.cost > before * 0.85
        {
            // Smaller, and no quicker: it is somebody else who keeps the GPU busy, and then the larger one is as good.
            let cost = self.cost;
            self.go(self.at + 1);
            (self.cost, self.stays) = (cost, 20);
            return;
        }
        self.stays = self.stays.saturating_sub(1);
        if self.cost > self.interval * TOO_MUCH && self.at > 0 && self.stays == 0 {
            let before = self.cost;
            self.go(self.at - 1);
            (self.before, self.patience) = (Some(before), (self.patience * 2).min(120));
        } else if self.rounds >= self.patience && self.at + 1 < self.steps.len() && self.expected(self.at + 1) <= self.interval * BUDGET {
            self.go(self.at + 1);
        }
    }

    /// The place has another size now.
    pub fn fit(&mut self, place: PixelSize) {
        let is_drawn = self.steps.last().is_some_and(|step| step.quality == Quality::Full);
        let each = self.cost / self.step().work();
        *self = Self::new(place, self.interval, is_drawn);
        self.cost = each * self.step().work();
        self.go(self.fitting());
    }

    fn fitting(&self) -> usize {
        (0..self.steps.len()).rev().find(|at| self.expected(*at) <= self.interval * BUDGET).unwrap_or(0)
    }

    fn expected(&self, at: usize) -> f64 {
        self.cost * self.steps[at].work() / self.step().work()
    }

    fn go(&mut self, at: usize) {
        if at != self.at {
            (self.cost, self.at, self.rounds) = (self.expected(at), at, 0);
            self.took.clear();
        }
    }
}

/// Where the picture is in its movement, by the clock: a frame that comes late shows what is up by then.
#[derive(Debug)]
pub(super) struct Clock {
    interval: f64,
    due: Instant,
    /// Seconds since it began to move.
    played: f64,
    /// Seconds into the movement.
    pub at: f64,
}

/// It gets going as softly as on the lock screen.
const SOFTLY: f64 = 0.6;
/// A longer wait is a window nobody saw. It goes on from where it was.
const STOOD_STILL: f64 = 0.25;

fn speed(played: f64) -> f64 {
    let share = (played / SOFTLY).min(1.0);
    share * share * (3.0 - 2.0 * share)
}

impl Clock {
    pub fn new(interval: f64, now: Instant) -> Self {
        Self { interval, due: now, played: 0.0, at: 0.0 }
    }

    /// When the frame being drawn belongs on screen.
    pub fn due(&self) -> Instant {
        self.due
    }

    /// One was handed over right now: on to the next. `lag` is how long the last one waited for the screen. Handed over just before
    /// the screen's own frame it would make that one only now and then, and move unevenly: then it is better a little earlier.
    pub fn go_on(&mut self, now: Instant, lag: Option<Duration>) {
        const CLOSE: Duration = Duration::from_micros(2500);
        const EARLIER: Duration = Duration::from_millis(1);
        let step = Duration::from_secs_f64(self.interval);
        let is_late = now > self.due + step / 2;
        let is_close = !is_late && lag.is_some_and(|lag| lag < CLOSE);
        let next = if is_late { now } else { self.due } + step - if is_close { EARLIER } else { Duration::ZERO };
        let gone = (next - self.due).as_secs_f64();
        let gone = if gone > STOOD_STILL { self.interval } else { gone };
        self.played += gone;
        self.at += gone * speed(self.played);
        self.due = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: PixelSize = PixelSize { width: 3456, height: 2160 };
    const PANEL: PixelSize = PixelSize { width: 840, height: 520 };
    const INTERVAL: f64 = 1.0 / 30.0;

    /// A Mac that works out so many pixels a second, and needs a moment for every frame.
    fn draws(pace: &Pace, speed: f64) -> Duration {
        Duration::from_secs_f64(0.002 + pace.step().work() / speed)
    }

    fn found(place: PixelSize, speed: f64) -> Pace {
        let mut pace = Pace::new(place, INTERVAL, true);
        pace.begin_small();
        while pace.climb(draws(&pace, speed)) {}
        pace
    }

    fn run(pace: &mut Pace, frames: usize, took: impl Fn(&Pace) -> Duration) -> usize {
        let mut changes = 0;
        for _ in 0..frames {
            let before = pace.step();
            pace.took(took(pace));
            changes += usize::from(pace.step() != before);
        }
        changes
    }

    #[test]
    fn a_small_place_looks_like_the_still_at_once() {
        let pace = found(PANEL, 300e6);
        assert_eq!(pace.step(), Step { size: PANEL, quality: Quality::Full });
    }

    #[test]
    fn a_window_gets_as_many_pixels_as_there_is_time_for() {
        assert_eq!(found(WINDOW, 1000e6).step(), Step { size: WINDOW, quality: Quality::Draft });
        let slow = found(WINDOW, 300e6);
        assert!(slow.step().size.width < 2700 && slow.step().size.width > 1600, "{:?}", slow.step());
        assert!(draws(&slow, 300e6).as_secs_f64() <= INTERVAL * BUDGET);
        assert!((slow.step().size.aspect() - WINDOW.aspect()).abs() < 0.01);
        let hopeless = found(WINDOW, 1e6);
        assert_eq!(hopeless.step(), hopeless.steps[0]);
    }

    #[test]
    fn a_mac_that_gets_busy_gets_smaller_frames_and_larger_ones_later() {
        let mut pace = found(WINDOW, 1000e6);
        let best = pace.step();
        assert_eq!(run(&mut pace, 600, |pace| draws(pace, 1000e6)), 0, "nothing to change");
        assert!(run(&mut pace, 300, |pace| draws(pace, 200e6)) <= 3);
        assert!(pace.step().size.width < best.size.width && draws(&pace, 200e6).as_secs_f64() < INTERVAL * TOO_MUCH);
        assert!(run(&mut pace, 3000, |pace| draws(pace, 1000e6)) <= 3);
        assert_eq!(pace.step(), best);
    }

    #[test]
    fn it_does_not_get_blurry_for_somebody_elses_work() {
        let mut pace = found(WINDOW, 1000e6);
        let best = pace.step();
        // One frame in five waits for another program.
        let count = std::cell::Cell::new(0);
        let now_and_then = |pace: &Pace| {
            count.set(count.get() + 1);
            draws(pace, 1000e6) + Duration::from_millis(if count.get() % 5 == 0 { 60 } else { 0 })
        };
        assert_eq!(run(&mut pace, 600, now_and_then), 0);
        // All of them wait, and smaller ones wait as long.
        assert!(run(&mut pace, 600, |_| Duration::from_millis(40)) <= 6);
        run(&mut pace, 60, |pace| draws(pace, 1000e6));
        assert_eq!(pace.step(), best);
    }

    #[test]
    fn another_place_keeps_what_was_learned() {
        let mut pace = found(PANEL, 300e6);
        pace.fit(WINDOW);
        assert!(pace.place == WINDOW && draws(&pace, 300e6).as_secs_f64() < INTERVAL * TOO_MUCH, "{:?}", pace.step());
        pace.fit(PANEL);
        assert_eq!(pace.step().size, PANEL);
        let mut video = Pace::new(PANEL, INTERVAL, false);
        video.fit(WINDOW);
        assert!(video.steps.iter().all(|step| step.quality == Quality::Draft));
    }

    #[test]
    fn a_tiny_place_has_a_step_too() {
        assert_eq!(Pace::new(PixelSize::new(40, 20), INTERVAL, false).step().size, PixelSize::new(40, 20));
    }

    #[test]
    fn it_starts_softly_and_a_round_takes_its_time() {
        let began = Instant::now();
        let mut clock = Clock::new(INTERVAL, began);
        let mut last = 0.0;
        for index in 0..30 {
            // Handed over a little late each time, which adds up to nothing.
            clock.go_on(clock.due() + Duration::from_millis(3), Some(Duration::from_millis(4)));
            let step = clock.at - last;
            assert!((0.0..INTERVAL * 1.001).contains(&step), "{index}: {step}");
            last = clock.at;
        }
        assert_eq!(clock.due(), began + Duration::from_secs_f64(INTERVAL) * 30);
        assert!((clock.at - (1.0 - 0.3)).abs() < 0.02, "{}", clock.at);
    }

    #[test]
    fn a_late_frame_is_made_up_for_and_a_hidden_window_is_not() {
        let mut clock = Clock::new(INTERVAL, Instant::now());
        (0..30).for_each(|_| clock.go_on(clock.due(), None));
        let at = clock.at;
        clock.go_on(clock.due() + Duration::from_millis(100), None);
        assert!((clock.at - at - 0.1 - INTERVAL).abs() < 0.001);
        let at = clock.at;
        clock.go_on(clock.due() + Duration::from_secs(600), None);
        assert!((clock.at - at - INTERVAL).abs() < 0.001);
    }

    #[test]
    fn it_keeps_away_from_the_edge_of_the_screens_frames() {
        // A screen with 120 frames a second. Handing over takes up to a millisecond more or less.
        let (screen, began) = (1.0 / 120.0, Instant::now());
        let mut clock = Clock::new(INTERVAL, began);
        let (mut lag, mut last, mut uneven) = (None, 0.0, Vec::new());
        for index in 0..300_u32 {
            let handed = clock.due().duration_since(began).as_secs_f64() + f64::from(index * 7 % 10) * 0.0001;
            let shown = (handed / screen).ceil() * screen;
            if (shown - last - INTERVAL).abs() > 0.001 {
                uneven.push(index);
            }
            clock.go_on(began + Duration::from_secs_f64(handed), lag);
            (lag, last) = (Some(Duration::from_secs_f64(shown - handed)), shown);
        }
        assert!(uneven.len() < 6 && uneven.last().is_none_or(|last| *last < 20), "{uneven:?}");
    }
}

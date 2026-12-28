use std::time::{Duration, Instant};

/// How evenly frames follow each other and how long one takes to draw.
#[derive(Default)]
pub(super) struct Meter {
    began: Option<Instant>,
    drawn: Option<Instant>,
    gaps: Vec<f32>,
    costs: Vec<f32>,
    /// When the mouse moved and no frame has shown it yet, and how long that took.
    asked: Option<Instant>,
    answers: Vec<f32>,
}

/// A longer gap is no late frame but a page that stood still.
const STILL: f32 = 250.0;

impl Meter {
    pub fn begin(&mut self) {
        self.began = Some(Instant::now());
    }

    pub fn ask(&mut self) {
        self.asked.get_or_insert_with(Instant::now);
    }

    pub fn end(&mut self) {
        let now = Instant::now();
        let ms = |from: Instant| now.duration_since(from).as_secs_f32() * 1000.0;
        if let Some(began) = self.began.take() {
            self.costs.push(ms(began));
        }
        if let Some(asked) = self.asked.take() {
            self.answers.push(ms(asked));
        }
        if let Some(gap) = self.drawn.replace(now).map(ms).filter(|gap| *gap < STILL) {
            self.gaps.push(gap);
        }
    }

    /// One line about the frames since the last one, and starts over.
    pub fn report(&mut self, refresh: Option<Duration>) -> String {
        let frame = refresh.map_or(1000.0 / 60.0, |refresh| refresh.as_secs_f32() * 1000.0);
        let (gaps, costs) = (Stats::of(std::mem::take(&mut self.gaps)), Stats::of(std::mem::take(&mut self.costs)));
        let answers = Stats::of(std::mem::take(&mut self.answers));
        (self.drawn, self.asked) = (None, None);
        let late = gaps.all.iter().filter(|gap| **gap > frame * 1.5).count();
        format!(
            "stats {} frames, screen {:.1} ms; gap mean {:.2} p95 {:.2} max {:.2} ms, {late} late; drawing mean {:.2} p95 {:.2} max {:.2} ms; \
             the mouse was answered after mean {:.1} max {:.1} ms",
            costs.all.len(),
            frame,
            gaps.mean,
            gaps.at(0.95),
            gaps.at(1.0),
            costs.mean,
            costs.at(0.95),
            costs.at(1.0),
            answers.mean,
            answers.at(1.0),
        )
    }
}

struct Stats {
    all: Vec<f32>,
    mean: f32,
}

impl Stats {
    fn of(mut all: Vec<f32>) -> Self {
        all.sort_by(f32::total_cmp);
        let mean = if all.is_empty() { 0.0 } else { all.iter().sum::<f32>() / all.len() as f32 };
        Self { all, mean }
    }
    fn at(&self, share: f32) -> f32 {
        self.all.get(((self.all.len().saturating_sub(1)) as f32 * share).round() as usize).copied().unwrap_or_default()
    }
}

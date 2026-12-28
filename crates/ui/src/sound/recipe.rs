//! What everything sounds like. Nothing is a recording: tones and breaths of noise, gone after a few hundredths of a second.

use std::f32::consts::{PI, TAU};

use super::{DIE_STOPS, DRUM_STOPS, Sound};

/// So many samples a second everything is made with, and every so many of them are kept.
const MADE: f32 = 48_000.0;
const KEPT: usize = 2;
/// The dice are the long ones, and nothing in them is so high.
const KEPT_OF_DICE: usize = 3;

/// How large what is pressed can be, from 0 to 1.
pub(super) const SIZES: [f32; 3] = [0.12, 0.5, 0.95];
/// So many of each click, a few percent apart, so that ten in a row are no machine.
pub(super) const TAKES: usize = 3;
const TICK_TAKES: usize = 2;
/// From the left to the right end of a slider, and from slow to fast.
pub(super) const PLACES: usize = 6;
pub(super) const SPEEDS: [f32; 2] = [0.4, 2.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Piece {
    Press {
        size: usize,
        take: usize,
    },
    Release {
        size: usize,
        take: usize,
    },
    Tick {
        place: usize,
        speed: usize,
        take: usize,
    },
    End,
    Land,
    Die,
    Drums,
    /// To wake the speaker.
    Nothing,
}

impl Piece {
    pub const HELLO: Self = Self::Press { size: 1, take: 1 };

    /// What fits best. `count` is another one each time.
    pub fn of(sound: Sound, count: usize) -> Self {
        let nearest =
            |to: f32, all: &[f32]| (0..all.len()).min_by(|a, b| (all[*a] - to).abs().total_cmp(&(all[*b] - to).abs())).unwrap_or(0);
        let take = count % TAKES;
        match sound {
            Sound::Press(big) => Self::Press { size: nearest(big, &SIZES), take },
            Sound::Release(big) => Self::Release { size: nearest(big, &SIZES), take },
            Sound::Tick { share, speed } => {
                let place = (share.clamp(0.0, 1.0) * (PLACES - 1) as f32).round() as usize;
                Self::Tick { place, speed: nearest(speed, &SPEEDS), take: count % TICK_TAKES }
            }
            Sound::End => Self::End,
            Sound::Land => Self::Land,
            Sound::Die => Self::Die,
            Sound::Drums => Self::Drums,
        }
    }

    pub fn all() -> Vec<Self> {
        let clicks = (0..SIZES.len()).flat_map(|size| (0..TAKES).map(move |take| (size, take)));
        let speeds = (0..SPEEDS.len()).flat_map(|speed| (0..TICK_TAKES).map(move |take| (speed, take)));
        let ticks = speeds.flat_map(|(speed, take)| (0..PLACES).map(move |place| Self::Tick { place, speed, take }));
        let mut all: Vec<_> = clicks.clone().map(|(size, take)| Self::Press { size, take }).collect();
        all.extend(clicks.map(|(size, take)| Self::Release { size, take }));
        all.extend(ticks);
        all.extend([Self::End, Self::Land, Self::Die, Self::Drums, Self::Nothing]);
        all
    }

    pub fn name(self) -> String {
        match self {
            Self::Press { size, take } => format!("press-{size}-{take}"),
            Self::Release { size, take } => format!("release-{size}-{take}"),
            Self::Tick { place, speed, take } => format!("tick-{place}-{speed}-{take}"),
            Self::End => "end".into(),
            Self::Land => "land".into(),
            Self::Die => "die".into(),
            Self::Drums => "drums".into(),
            Self::Nothing => "nothing".into(),
        }
    }

    fn make(self, tape: &mut Tape) {
        // From a little lower to a little higher.
        let apart = |take: usize| take as f32 / (TAKES - 1) as f32 * 2.0 - 1.0;
        match self {
            Self::Press { size, take } => {
                let big = SIZES[size];
                tape.click(210.0 - big * 70.0, 2700.0 - big * 900.0, 0.3 + big * 0.1, apart(take), 0.0);
            }
            Self::Release { size, take } => tape.click(290.0 - SIZES[size] * 60.0, 3500.0, 0.11, apart(take), 0.0),
            Self::Tick { place, speed, .. } => {
                let (share, loud) = (place as f32 / (PLACES - 1) as f32, (0.3 + SPEEDS[speed] * 0.05).min(0.42));
                tape.hiss(2300.0 + share * 1700.0, 4.0, 0.009, loud, 0.0);
                tape.tone(Wave::Triangle, [1150.0 + share * 650.0; 2], 0.012, 0.055, 0.0);
                tape.even(1.16 * loud);
            }
            Self::End => {
                tape.tone(Wave::Sine(0.05), [120.0, 62.0], 0.08, 0.5, 0.0);
                tape.hiss(900.0, 1.0, 0.02, 0.25, 0.0);
            }
            Self::Land => {
                tape.click(240.0, 3000.0, 0.09, 0.3, 0.0);
                tape.click(190.0, 2300.0, 0.13, -0.3, 0.034);
            }
            Self::Die => tape.throw(&DIE_STOPS),
            Self::Drums => tape.throw(&DRUM_STOPS),
            Self::Nothing => tape.put(0.0, 0.01, |_, _| 0.0),
        }
    }

    /// As it lies on the disk: one channel, 16 bits.
    pub fn wave(self) -> Vec<u8> {
        let kept = if matches!(self, Self::Die | Self::Drums) { KEPT_OF_DICE } else { KEPT };
        let samples = every(&self.samples(), kept);
        let rate = MADE as u32 / kept as u32;
        let mut file = Vec::with_capacity(44 + samples.len() * 2);
        file.extend(b"RIFF");
        file.extend((36 + samples.len() as u32 * 2).to_le_bytes());
        file.extend(b"WAVEfmt ");
        file.extend(16_u32.to_le_bytes());
        file.extend([1_u16, 1].iter().flat_map(|v| v.to_le_bytes()));
        file.extend([rate, rate * 2].iter().flat_map(|v| v.to_le_bytes()));
        file.extend([2_u16, 16].iter().flat_map(|v| v.to_le_bytes()));
        file.extend(b"data");
        file.extend((samples.len() as u32 * 2).to_le_bytes());
        file.extend(samples.iter().flat_map(|v| ((v.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes()));
        file
    }

    pub(super) fn samples(self) -> Vec<f32> {
        // The same noise at every start, so a file that is there already is the right one.
        let seed = self.name().bytes().fold(0x9e37_79b9_u32, |seed, byte| (seed ^ u32::from(byte)).wrapping_mul(0x0100_0193));
        let mut tape = Tape { samples: Vec::new(), noise: seed | 1 };
        self.make(&mut tape);
        tape.done()
    }
}

#[derive(Clone, Copy)]
enum Wave {
    /// Goes from one pitch to the other in so many seconds.
    Sine(f32),
    Triangle,
}

struct Tape {
    samples: Vec<f32>,
    noise: u32,
}

/// There at once, and a thousandth of it after `fall`.
fn level(t: f32, rise: f32, fall: f32) -> f32 {
    if t < rise { t / rise } else { 0.001_f32.powf((t - rise) / fall) }
}

impl Tape {
    /// From -1 to 1.
    fn any(&mut self) -> f32 {
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        self.noise as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    fn put(&mut self, after: f32, seconds: f32, mut next: impl FnMut(&mut Self, f32) -> f32) {
        let (from, count) = ((after * MADE) as usize, (seconds * MADE) as usize);
        self.samples.resize(self.samples.len().max(from + count), 0.0);
        for i in 0..count {
            let value = next(self, i as f32 / MADE);
            self.samples[from + i] += value;
        }
    }

    fn tone(&mut self, wave: Wave, [from, to]: [f32; 2], fall: f32, loud: f32, after: f32) {
        const RISE: f32 = 0.002;
        let mut phase = 0.0_f32;
        self.put(after, RISE + fall, |_, t| {
            let (value, pitch) = match wave {
                Wave::Sine(slide) => ((phase * TAU).sin(), from * (to / from).powf((t / slide).min(1.0))),
                Wave::Triangle => (1.0 - 4.0 * ((phase + 0.25).fract() - 0.5).abs(), from),
            };
            phase = (phase + pitch / MADE).fract();
            value * loud * level(t, RISE, fall)
        });
    }

    /// Noise through a filter that lets `about` through. The higher `narrow`, the less beside it.
    fn hiss(&mut self, about: f32, narrow: f32, fall: f32, loud: f32, after: f32) {
        const RISE: f32 = 0.001;
        let turn = TAU * about / MADE;
        let wide = turn.sin() / (2.0 * narrow);
        let (b, a1, a2) = (wide / (1.0 + wide), -2.0 * turn.cos() / (1.0 + wide), (1.0 - wide) / (1.0 + wide));
        let (mut x, mut y) = ([0.0; 2], [0.0; 2]);
        self.put(after, RISE + fall, |own, t| {
            let new = own.any();
            let value = b * (new - x[1]) - a1 * y[0] - a2 * y[1];
            (x, y) = ([new, x[0]], [value, y[0]]);
            value * loud * level(t, RISE, fall)
        });
    }

    fn click(&mut self, low: f32, high: f32, loud: f32, apart: f32, after: f32) {
        let low = low * (1.0 + 0.03 * apart);
        self.tone(Wave::Sine(0.03), [low, low * 0.7], 0.05, loud, after);
        self.hiss(high * (1.0 + 0.05 * apart), 1.6, 0.012, loud * 1.1, after);
        self.hiss(5600.0, 2.0, 0.004, loud * 0.5, after);
    }

    /// A ratchet that slows down, and a knock for each that stops.
    fn throw(&mut self, stops: &[f32]) {
        let last = stops.last().copied().unwrap_or(0.0);
        let mut t = 0.0;
        while t < last - 0.04 {
            let about = 2950.0 + self.any() * 750.0;
            self.hiss(about, 3.0, 0.008, 0.2, t);
            t += 0.026 + t * 0.06;
        }
        for (i, stop) in stops.iter().enumerate() {
            let i = i as f32;
            let apart = self.any();
            self.click(200.0 - i * 16.0, 2500.0, 0.15 + i * 0.05, apart, *stop);
        }
    }

    /// So short a noise comes out louder or quieter by chance. That would be heard as a rough spot on the slider.
    fn even(&mut self, much: f32) {
        let is = self.samples.iter().map(|sample| sample * sample).sum::<f32>().sqrt();
        self.samples.iter_mut().for_each(|sample| *sample *= much / is);
    }

    /// Ends where nobody hears it any more.
    fn done(mut self) -> Vec<f32> {
        const QUIET: f32 = 2.4e-3;
        const OUT: usize = 48;
        let last = self.samples.iter().rposition(|sample| sample.abs() > QUIET).map_or(self.samples.len(), |last| last + OUT);
        self.samples.truncate(last);
        let count = self.samples.len();
        for (i, sample) in self.samples.iter_mut().rev().enumerate().take(OUT.min(count)) {
            *sample *= i as f32 / OUT as f32;
        }
        self.samples
    }
}

/// Every `n`-th sample, without what would be too high for that.
fn every(samples: &[f32], n: usize) -> Vec<f32> {
    const REACH: i32 = 24;
    let edge = 0.46 / n as f32;
    let weights: Vec<f32> = (-REACH..=REACH)
        .map(|k| {
            let k = k as f32;
            let wave = if k == 0.0 { 2.0 * edge } else { (TAU * edge * k).sin() / (PI * k) };
            wave * (0.5 + 0.5 * (PI * k / (REACH + 1) as f32).cos())
        })
        .collect();
    let at = |i: i32| usize::try_from(i).ok().and_then(|i| samples.get(i)).copied().unwrap_or(0.0);
    (0..samples.len()).step_by(n).map(|i| weights.iter().zip(-REACH..).map(|(weight, k)| weight * at(i as i32 + k)).sum()).collect()
}

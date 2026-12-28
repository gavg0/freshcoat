//! "Keep" and "Not this", as large as they are, on the picture they are said about.

use std::sync::Arc;

use freshcoat_kit::RGB;
use freshcoat_render::{Card, Plate, Print, word};
use freshcoat_ui::fg;
use gpui::Rgba;

use super::leaf::{Room, Spot};
use crate::Verdict;

/// Pixels, so they are sharp on every display.
const PIXELS: f64 = 380.0;
const WIDTH: f64 = 118.0;
/// At 1440 × 900 points: how high a plate is, how much of the picture's width a word may take, and how far it is from the side
/// that stays in the window.
const HIGH: f32 = 180.0;
const MOST: f32 = 0.6;
const SIDE: f32 = 0.05;
const UP: f32 = 0.03;

#[derive(Default)]
pub struct Words {
    plates: [Option<Arc<Plate>>; 2],
}

impl Words {
    pub fn new() -> Self {
        let cream = Rgba::from(fg());
        let color = RGB::new(cream.r, cream.g, cream.b);
        Self { plates: ["Keep", "Not this"].map(|text| word(text, PIXELS, WIDTH, color).ok().map(Arc::new)) }
    }

    /// It is written on the picture, so it turns and shrinks with it.
    pub fn card(&self, verdict: Verdict, seen: f32, [x, y, wide, high, turn]: Spot, room: Room) -> Option<Card> {
        let index = match verdict {
            Verdict::Keep => 0,
            Verdict::NotThis => 1,
            Verdict::Next | Verdict::Turned => return None,
        };
        let plate = self.plates[index].as_ref()?;
        let tall = (HIGH * room.unit / room.height).min(wide * MOST / plate.aspect());
        let grown = tall * high * (0.8 + 0.2 * seen);
        let size = [grown * plate.aspect(), grown];
        let side = wide / 2.0 - wide * SIDE - tall * high * plate.aspect() / 2.0;
        let (across, down) = (if index == 0 { -side } else { side }, -UP * high);
        let (sin, cos) = turn.sin_cos();
        let at = [x + (across * cos - down * sin) * room.height / room.width, y + across * sin + down * cos];
        Some(Card { turn, shown: seen, ..Card::new(Print::Plate(plate.clone()), at, size) })
    }
}

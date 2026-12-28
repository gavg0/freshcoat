//! What a hand hears: a click under a finger, a tick for every mark it passes, dice that rattle. Everything else is silent.
//!
//! Nothing sounds before `start`, which only the app itself says: no test and no lab does it unasked.

mod player;
mod recipe;
#[cfg(test)]
mod tests;

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{App, BorrowAppContext, Global};

use player::Player;
pub use player::{Silence, silence};
use recipe::Piece;

/// When a die on its own comes to rest, and each of the four digits beside one, in seconds.
pub(crate) const DIE_STOPS: [f32; 1] = [0.48];
pub(crate) const DRUM_STOPS: [f32; 4] = [0.46, 0.59, 0.72, 0.85];
/// So many marks a slider has for the ear.
pub(crate) const MARKS: f32 = 40.0;
/// Closer together than this nobody hears two ticks apart.
const APART: Duration = Duration::from_millis(22);
/// Two presses this close together are one finger on a button that lies on another.
const ONE_PRESS: Duration = Duration::from_millis(5);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sound {
    /// A finger on a button, from the smallest at 0 to the largest at 1, and off it.
    Press(f32),
    Release(f32),
    /// A mark goes by: how far to the right, from 0 to 1, and how fast, in sliders a second.
    Tick {
        share: f32,
        speed: f32,
    },
    /// It goes no further.
    End,
    /// It latches where a click sent it.
    Land,
    Die,
    Drums,
}

enum To {
    Mac {
        folder: PathBuf,
        player: Option<Player>,
    },
    /// Nobody hears it, but it is written down.
    List(Rc<RefCell<Vec<Sound>>>),
}

struct Sounds {
    to: To,
    is_on: bool,
    /// When a button was pressed that is still down, and how large it is.
    pressed: Cell<Option<(Instant, f32)>>,
    ticked: Cell<Option<Instant>>,
    /// Counts, so the same click never comes twice in a row.
    takes: Cell<usize>,
}

impl Global for Sounds {}

impl Sounds {
    fn new(to: To, is_on: bool) -> Self {
        Self { to, is_on, pressed: Cell::default(), ticked: Cell::default(), takes: Cell::default() }
    }

    fn switch(&mut self, is_on: bool, greets: bool) {
        self.is_on = is_on;
        if let To::Mac { folder, player } = &mut self.to {
            // Without a player there is no thread, and macOS keeps nothing of ours.
            *player = is_on.then(|| Player::new(folder.clone(), greets));
        }
    }

    fn play(&self, sound: Sound, now: Instant) -> bool {
        let is_soon = |then: Option<Instant>, within| then.is_some_and(|then| now.saturating_duration_since(then) < within);
        match sound {
            Sound::Press(_) if is_soon(self.pressed.get().map(|(then, _)| then), ONE_PRESS) => return false,
            Sound::Press(size) => self.pressed.set(Some((now, size))),
            Sound::Tick { .. } if is_soon(self.ticked.get(), APART) => return false,
            Sound::Tick { .. } => self.ticked.set(Some(now)),
            _ => {}
        }
        self.takes.set(self.takes.get() + 1);
        match &self.to {
            To::Mac { player, .. } => player.iter().for_each(|player| player.play(Piece::of(sound, self.takes.get()), now)),
            To::List(heard) => heard.borrow_mut().push(sound),
        }
        true
    }
}

/// From now on there are sounds, played from files in `folder`, which are made there if they are missing.
pub fn start(folder: PathBuf, is_on: bool, cx: &mut App) {
    let mut sounds = Sounds::new(To::Mac { folder, player: None }, false);
    sounds.switch(is_on, false);
    cx.set_global(sounds);
}

/// Switched on, it lets a click be heard.
pub fn switch(is_on: bool, cx: &mut App) {
    if cx.has_global::<Sounds>() {
        cx.update_global::<Sounds, _>(|sounds, _| sounds.switch(is_on, true));
    }
}

/// For tests and the lab: what would be heard, in a list.
pub fn listen(cx: &mut App) -> Rc<RefCell<Vec<Sound>>> {
    let heard = Rc::<RefCell<Vec<Sound>>>::default();
    cx.set_global(Sounds::new(To::List(heard.clone()), true));
    heard
}

/// Whether it is heard. A button does it by `controls::heard`.
pub fn play(sound: Sound, cx: &App) -> bool {
    cx.try_global::<Sounds>().is_some_and(|sounds| sounds.is_on && sounds.play(sound, Instant::now()))
}

/// The finger is off whatever was pressed. Everything that may be pressed says so, and it is heard once.
pub fn release(cx: &App) {
    if let Some((_, size)) = cx.try_global::<Sounds>().and_then(|sounds| sounds.pressed.take()) {
        play(Sound::Release(size), cx);
    }
}

/// The mouse has come to something that can be heard.
pub(crate) fn wake(cx: &App) {
    if let Some(Sounds { to: To::Mac { player: Some(player), .. }, .. }) = cx.try_global() {
        player.wake(Instant::now());
    }
}

/// Something that turns or is pulled past marks, and what it lets hear.
#[derive(Clone, Debug, Default)]
pub struct Dial {
    /// Counted in marks.
    at: f32,
    mark: f32,
    speed: f32,
    clock: Option<Instant>,
    is_past: bool,
}

impl Dial {
    /// It is there without having passed anything.
    pub fn rest(&mut self, at: f32) {
        (self.at, self.mark, self.speed, self.clock) = (at, at.round(), 0.0, None);
    }

    /// It has come to `at`. `share` is how high the tick is, from 0 to 1.
    pub fn turn(&mut self, at: f32, share: f32, cx: &App) {
        if let Some(speed) = self.passes(at, Instant::now())
            && play(Sound::Tick { share, speed }, cx)
        {
            self.mark = at.round();
        }
    }

    /// How fast it passes a mark, if it does.
    pub(crate) fn passes(&mut self, at: f32, now: Instant) -> Option<f32> {
        if at == self.at {
            return None;
        }
        let gone = self.clock.map_or(0.0083, |then| now.saturating_duration_since(then).as_secs_f32().max(0.004));
        let speed = ((at - self.at).abs() / MARKS / gone).min(6.0);
        self.speed = self.speed * 0.6 + speed * 0.4;
        (self.at, self.clock) = (at, Some(now));
        (at.round() != self.mark).then_some(self.speed)
    }

    /// A slider has come to `share`.
    pub(crate) fn slide(&mut self, share: f32, cx: &App) {
        self.turn(share * MARKS, share, cx);
    }

    /// A hand is `past` points beyond the end at `share`. That is heard once, until it has come back.
    pub(crate) fn push(&mut self, share: f32, past: f32, cx: &App) {
        if past != 0.0 && !self.is_past {
            self.is_past = true;
            play(Sound::End, cx);
        } else if share.min(1.0 - share) * MARKS > 0.5 {
            self.is_past = false;
        }
    }
}

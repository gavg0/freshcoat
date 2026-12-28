//! What the page and its scenes agree on. The page owns the way through the introduction, the film behind everything, the title,
//! the line, the main button and Skip. A scene says every frame what those show and brings what else lies in the window.

use freshcoat_render::{Bend, Card, Face, Passage, Shot, Way};
use gpui::{AnyElement, Bounds, Context, EventEmitter, Pixels, Point, Render, SharedString, Size, Window};

pub const SCENES: usize = 6;
pub const LAST: usize = SCENES - 1;

/// How the scene after each one comes. The last one builds its own.
pub const WAYS: [Way; LAST] = [Way::Coat, Way::Ring, Way::Grain, Way::Melt, Way::Slices];

/// The frame a scene is asked about.
#[derive(Clone, Copy, Debug)]
pub struct Tick {
    /// Seconds since the last one, never more than a tenth.
    pub dt: f32,
    pub view: Size<Pixels>,
    /// Where the window is, seen from this scene: 0 is on it, -0.4 still on the way there from the one before, 0.4 on the way
    /// to the next. Within -1..1 for every scene that is asked.
    pub off: f32,
    /// Its words are up. Buttons and things that belong to them come and go with this.
    pub is_told: bool,
    /// Nobody is scrolling, and the window rests on it. Only then anything goes on by itself.
    pub is_on: bool,
    /// All of the introduction goes, and what lies over the picture has to be gone before that turns away.
    pub is_leaving: bool,
}

/// What it looks like in this frame.
#[derive(Clone, Debug)]
pub struct Said {
    /// One word or more in each line.
    pub title: Vec<SharedString>,
    /// Under everything, at the bottom left. Lines are divided by \n.
    pub line: SharedString,
    /// What lies over the whole window while it rests here, and what the way to its neighbours begins and ends with.
    pub face: Face,
    /// A change of its own picture that is under way.
    pub change: Option<Passage>,
    /// `Face::Held` under its strips is the frame that is on screen now, also if it held another one before.
    pub catches: bool,
    pub bend: Bend,
    /// How fast the pictures move: 1 as they do, 0 is standing still.
    pub pace: f32,
    /// The main button. None: it isn't there now.
    pub button: Option<SharedString>,
    /// How far the title and Skip stay below the top edge because something else lies there, in points.
    pub top: f32,
    /// It needs the next frame. The film asks for its own.
    pub is_moving: bool,
}

/// Words of a scene's own that lie straight on the picture.
#[derive(Clone, Copy, Debug)]
pub struct Room {
    pub at: Bounds<Pixels>,
    /// How much of them is there, besides `is_told`.
    pub shown: f32,
    /// In poster type, which can be read on less of a shade.
    pub is_large: bool,
}

/// What a scene asks the page for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Next,
    /// The introduction is over, as with Skip.
    Leave,
}

/// `Render` draws what the scene has in the window besides the words, as large as the window: over the film, under the words.
pub trait Scene: Render + EventEmitter<Ask> + Sized {
    /// The window comes to it, from the next one if `back`. It may have been here before and goes on with what it showed then.
    fn enter(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>);

    /// The window is somewhere else now, and nothing of it can be seen.
    fn leave(&mut self, cx: &mut Context<Self>);

    /// Everything of it a frame further. Asked before it is rendered, only while it can be seen.
    fn step(&mut self, tick: &Tick, window: &mut Window, cx: &mut Context<Self>) -> Said;

    /// Another shot than the usual one for the way from the scene before it, which shows `before`. `done` is 0..1.
    fn arrive(&self, _before: &Face, _done: f32) -> Option<Shot> {
        None
    }

    /// What lies at the left of the main button.
    fn beside(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<AnyElement> {
        None
    }

    /// The title and the line it begins with. Their letters are drawn unseen while the window still rests on the scene before,
    /// because all of them at once take longer than a frame the first time.
    fn first_words(&self) -> (Vec<SharedString>, SharedString) {
        Default::default()
    }

    /// A small line in mono under the title.
    fn note(&self) -> Option<SharedString> {
        None
    }

    /// Where words of its own lie. The page lays as much of a shade under them as they need, and it comes and goes with `is_told`.
    fn rooms(&self) -> Vec<Room> {
        Vec::new()
    }

    /// Prints that lie over the picture. They are the scene's own business on the way from it and to it, too.
    fn cards(&self) -> Vec<Card> {
        Vec::new()
    }

    /// Its main button may be pressed, but there is something better to do first.
    fn is_quiet(&self) -> bool {
        false
    }

    /// The upright parts its picture falls apart into, left and right in shares of the window. A shade fills those it lies in from
    /// one edge of the window on, because a cloud over the edge of two pictures is a stain on the paler one.
    fn strips(&self) -> Vec<(f32, f32)> {
        Vec::new()
    }

    /// The pointer over the window, None when it has left.
    fn point(&mut self, _at: Option<Point<Pixels>>, _cx: &mut Context<Self>) {}

    /// Somebody holds something in it. Until that is let go no scrolling leads away from here.
    fn is_held(&self) -> bool {
        false
    }

    /// Whether it did something with a key. Arrows, Return and Escape belong to the page, and Space if the scene doesn't want it.
    fn key(&mut self, _key: &str, _cx: &mut Context<Self>) -> bool {
        false
    }

    fn key_up(&mut self, _key: &str, _cx: &mut Context<Self>) {}
}

//! The controls that lie on a picture. All of them are flat and translucent, and every state fades or springs.

mod button;
mod chip;
mod clip;
mod dice;
mod field;
mod hint;
mod menu;
mod paint;
mod panel;
mod play_sign;
mod scroller;
mod segmented;
mod slider;
mod small;
mod squeeze;
mod stepper;
mod strip;
mod tip;
mod touch;

pub use button::{Button, button};
pub use chip::{Chip, Swatch, chip, swatch};
pub use clip::{Clip, clip};
pub use dice::{DiceRow, Die, dice_row, die};
pub use field::{Field, FieldDid, text_field};
pub use hint::{About, Hint, Side, is_occupied};
pub use menu::{ContextMenu, Item, Menu, context_menu, context_menu_with, item, line_item, menu};
pub use paint::{Paint, flowing};
pub use panel::{KeyCap, Panel, divider, dot, key_cap, panel, panel_title, picture_edge, shadow};
pub use play_sign::{PLAY_SIGN_INSET, PlaySign, play_sign};
pub use scroller::{Scroller, scroller};
pub use segmented::{Segment, Segmented, segment, segmented};
pub use slider::{ROW_GAP, Slider, slider};
pub use small::{Toggle, toggle};
pub use squeeze::{Squeeze, r, squeeze};
pub use stepper::{Step, Stepper, step, stepper};
pub use strip::{DragStrip, PullOut, StripHandle, drag_strip};
pub use tip::{Tip, tip, tipped};
pub use touch::{Touch, Touched, child_id, heard, over, touch, touch_with, wire, wire_press, wire_silent, wire_with};

/// Whether a hand is still at it. What costs something to do waits for `Done`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Changing,
    Done,
}

pub(crate) fn bind(cx: &mut gpui::App) {
    field::bind(cx);
    menu::bind(cx);
}

#[cfg(test)]
pub(crate) use {
    clip::mask,
    dice::{digits, number_in, other_face, stop},
    hint::put,
    paint::contrast,
    segmented::thumb,
    slider::{GIVES, Scale, give, meant, read, share_at, under},
    strip::{into_view, thrown},
};

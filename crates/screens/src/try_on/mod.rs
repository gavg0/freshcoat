//! Try on: Freshcoat steps aside, the picture is on the real desktop, and a small panel at the bottom leaves it on or puts the old
//! one back.

mod backstage;
mod key_button;
mod live;
mod looks;
mod session;
mod stage;
mod view;

use std::rc::Rc;

use freshcoat_desktop::RealMac;
use freshcoat_model::{TryThis, WallpaperModel};
use gpui::{App, Entity, Window};

pub use backstage::{Backstage, Moment, RecordingBackstage, Shell};
pub use live::LiveBackstage;
pub use session::{End, Look, Progress, TryOnSession};
pub use stage::{current, init_with};
pub use view::{PanelRoot, TryOnView};

/// Once at start-up, after `freshcoat_model::init`. Only the bundled app hides windows; anywhere else it is written down.
pub fn init(cx: &mut App) {
    let backstage: Rc<dyn Backstage> = match RealMac::claim() {
        Some(mac) => Rc::new(LiveBackstage::new(mac)),
        None => Rc::new(RecordingBackstage::default()),
    };
    init_with(backstage, cx);
}

/// Shows a picture on the real desktop with the panel to leave it on or go back. What `freshcoat_model::try_on` ends up at.
pub fn try_on(this: TryThis, model: &Entity<WallpaperModel>, window: &mut Window, cx: &mut App) {
    stage::open(this, model, window, cx);
}

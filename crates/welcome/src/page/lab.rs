//! For the lab, which has no hand.

use gpui::Context;

use super::Welcome;

#[doc(hidden)]
impl Welcome {
    /// `scene` from 1.
    pub fn go_to(&mut self, scene: usize, cx: &mut Context<Self>) {
        self.place.go(scene.saturating_sub(1));
        cx.notify();
    }

    pub fn on(&mut self, forward: bool, cx: &mut Context<Self>) {
        if forward {
            self.go_on(cx)
        } else {
            self.place.back()
        }
        cx.notify();
    }

    /// How the pictures came since the last time.
    pub fn report(&mut self) -> String {
        self.film.report()
    }

    /// Puts the window so far on the way to the next scene and holds it there. None lets it go.
    pub fn pull(&mut self, share: Option<f32>, cx: &mut Context<Self>) {
        match share {
            Some(share) => self.place.pin(share),
            None => self.place.unpin(),
        }
        cx.notify();
    }
}

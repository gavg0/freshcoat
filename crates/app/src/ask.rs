//! What reaches Freshcoat from outside its window: the menu bar item, the Dock, another start, a file in Finder. All of it goes
//! through one channel, so none of it lands in the middle of a gpui update.

use std::path::PathBuf;

use async_channel::{Receiver, Sender};
use freshcoat_kit::Showing;
use freshcoat_model::{Recent, Route};
use objc2_foundation::{NSString, NSURL};

#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Show the window as it was left.
    Open,
    /// Show the window on a page.
    Go(Route),
    ToggleSettings,
    LookForUpdates,
    Set(Showing),
    Skip,
    Stay,
    /// What runs goes on again, or what was on before Freshcoat was told to leave the desktop alone.
    GoOn,
    BackToNow,
    GoBack(Recent),
    ExportAll,
    PickFiles,
    Files(Vec<PathBuf>),
    /// The window goes, the pictures go on.
    Leave,
    Quit,
}

#[derive(Clone)]
pub struct Asks(Sender<Ask>);

impl Asks {
    pub fn new() -> (Self, Receiver<Ask>) {
        let (send, receive) = async_channel::unbounded();
        (Self(send), receive)
    }

    pub fn tell(&self, ask: Ask) {
        self.0.try_send(ask).ok();
    }
}

/// The files behind what macOS asks an app to open: `file:///Users/me/Autumn%20leaves.freshcoat`.
pub fn files(urls: &[String]) -> Vec<PathBuf> {
    let url = |url: &String| NSURL::URLWithString(&NSString::from_str(url)).filter(|url| url.isFileURL());
    urls.iter().filter_map(|text| url(text)?.to_file_path()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_become_files() {
        let urls = ["file:///Users/me/Autumn%20leaves.freshcoat", "https://example.com/a.freshcoat"].map(String::from);
        assert_eq!(files(&urls), [PathBuf::from("/Users/me/Autumn leaves.freshcoat")]);
    }
}

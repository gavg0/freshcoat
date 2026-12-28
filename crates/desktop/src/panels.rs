//! macOS's own panels: files in, files out, a colour from the screen, a file shown in Finder. None of them needs a permission.
//!
//! All of them open when called, on the main thread, and answer later. They never block: a panel that did would run its own
//! event loop in the middle of a gpui update.

use std::{future::Future, path::PathBuf};

use block2::RcBlock;
use freshcoat_kit::{RGB, VIDEO_ENDINGS, bundle::EXTENSION};
use objc2::{ClassType, MainThreadMarker, Message, msg_send, rc::Retained};
use objc2_app_kit::{NSColor, NSColorSampler, NSColorSpace, NSModalResponse, NSModalResponseOK, NSOpenPanel, NSSavePanel, NSWorkspace};
use objc2_foundation::{NSArray, NSString, NSURL};
use objc2_uniform_type_identifiers::{UTType, UTTypeImage};

/// What the open panel lets you pick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenKind {
    /// Everything that can come into the library: photos, the videos that become photos that move, folders with both, and
    /// Freshcoat's own files.
    Library,
    /// One to write into.
    Folder,
}

#[derive(Clone, Copy, Debug)]
pub struct OpenPanel<'a> {
    pub kind: OpenKind,
    /// The word on the button: "Add"
    pub prompt: &'a str,
    pub several: bool,
}

// macOS can answer with no panel at all, and objc2's own `openPanel` and `savePanel` panic then.

fn new_open_panel() -> Option<Retained<NSOpenPanel>> {
    MainThreadMarker::new()?;
    // SAFETY: the signature of NSOpenPanel.h, on the main thread.
    unsafe { msg_send![NSOpenPanel::class(), openPanel] }
}

fn new_save_panel() -> Option<Retained<NSSavePanel>> {
    MainThreadMarker::new()?;
    // SAFETY: the signature of NSSavePanel.h, on the main thread.
    unsafe { msg_send![NSSavePanel::class(), savePanel] }
}

impl OpenPanel<'_> {
    /// The files that were picked. Empty when it was cancelled.
    pub fn open(self) -> impl Future<Output = Vec<PathBuf>> + use<> {
        let (send, receive) = async_channel::bounded(1);
        if let Some(panel) = new_open_panel() {
            panel.setAllowsMultipleSelection(self.several);
            let is_folder = self.kind == OpenKind::Folder;
            panel.setCanChooseFiles(!is_folder);
            panel.setCanChooseDirectories(true);
            panel.setCanCreateDirectories(is_folder);
            panel.setPrompt(Some(&NSString::from_str(self.prompt)));
            panel.setAllowedContentTypes(&types(&self.kind));
            let there = panel.clone();
            let answer = RcBlock::new(move |response: NSModalResponse| {
                let picked = if response == NSModalResponseOK {
                    there.URLs().iter().filter_map(|url| url.to_file_path()).collect()
                } else {
                    Vec::new()
                };
                send.try_send(picked).ok();
            });
            panel.beginWithCompletionHandler(&answer);
        }
        async move { receive.recv().await.unwrap_or_default() }
    }
}

/// Where to write a file. None when it was cancelled. The panel asks itself before a file is replaced, and with several endings
/// it lets you pick one. The first one is what it starts with.
pub fn save_panel(name: &str, endings: &[&str], prompt: &str) -> impl Future<Output = Option<PathBuf>> + use<> {
    let (send, receive) = async_channel::bounded(1);
    if let Some(panel) = new_save_panel() {
        let kinds: Vec<_> = endings.iter().filter_map(|ending| kind_of(ending)).collect();
        panel.setNameFieldStringValue(&NSString::from_str(&format!("{name}.{}", endings.first().unwrap_or(&""))));
        panel.setPrompt(Some(&NSString::from_str(prompt)));
        panel.setAllowedContentTypes(&NSArray::from_retained_slice(&kinds));
        panel.setShowsContentTypes(kinds.len() > 1);
        panel.setCanCreateDirectories(true);
        let there = panel.clone();
        let answer = RcBlock::new(move |response: NSModalResponse| {
            send.try_send((response == NSModalResponseOK).then(|| there.URL()?.to_file_path()).flatten()).ok();
        });
        panel.beginWithCompletionHandler(&answer);
    }
    async move { receive.recv().await.ok().flatten() }
}

/// The eyedropper: a colour from anywhere on the screen, as sRGB. None when it was cancelled.
pub fn pick_color() -> impl Future<Output = Option<RGB>> {
    let (send, receive) = async_channel::bounded(1);
    if MainThreadMarker::new().is_some() {
        let sampler = NSColorSampler::new();
        let answer = RcBlock::new(move |color: *mut NSColor| {
            // SAFETY: null or a colour that lives as long as this call.
            send.try_send(unsafe { color.as_ref() }.and_then(rgb)).ok();
        });
        // SAFETY: AppKit calls the block once, on the main thread, and keeps the sampler until then.
        unsafe { sampler.showSamplerWithSelectionHandler(&answer) };
    }
    async move { receive.recv().await.ok().flatten() }
}

fn rgb(color: &NSColor) -> Option<RGB> {
    let color = color.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
    let part = |value: f64| (value as f32).clamp(0.0, 1.0);
    Some(RGB::new(part(color.redComponent()), part(color.greenComponent()), part(color.blueComponent())))
}

/// Shows files in Finder, selected.
pub fn reveal(files: &[PathBuf]) {
    let urls: Vec<_> = files.iter().filter_map(NSURL::from_file_path).collect();
    if !urls.is_empty() {
        NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&urls));
    }
}

fn kind_of(ending: &str) -> Option<Retained<UTType>> {
    UTType::typeWithFilenameExtension(&NSString::from_str(ending))
}

/// An empty list allows every file.
fn types(kind: &OpenKind) -> Retained<NSArray<UTType>> {
    let kinds: Vec<Retained<UTType>> = match kind {
        // SAFETY: a constant.
        OpenKind::Library => {
            let image = unsafe { UTTypeImage }.retain();
            [image].into_iter().chain(VIDEO_ENDINGS.into_iter().chain([EXTENSION]).filter_map(kind_of)).collect()
        }
        OpenKind::Folder => Vec::new(),
    };
    NSArray::from_retained_slice(&kinds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picked_colour_comes_as_srgb() {
        let color = |color: Retained<NSColor>| rgb(&color).map(|c| [c.r, c.g, c.b].map(|v| (v * 255.0).round() as i32));
        assert_eq!(color(NSColor::colorWithSRGBRed_green_blue_alpha(1.0, 0.5, 0.0, 1.0)), Some([255, 128, 0]));
        // Outside sRGB: the nearest it has.
        assert_eq!(color(NSColor::colorWithDisplayP3Red_green_blue_alpha(0.0, 1.0, 0.0, 1.0)), Some([0, 255, 0]));
    }

    #[test]
    fn endings_and_photos_have_a_type() {
        let photos = types(&OpenKind::Library);
        let takes = |ending: &str| kind_of(ending).is_some_and(|kind| photos.iter().any(|own| kind.conformsToType(&own)));
        assert!(["heic", "JPG", "png", "webp", "mov", "MP4", "m4v", "freshcoat"].into_iter().all(takes));
        assert!(!["txt", "pdf", "mp3"].into_iter().any(takes));
    }
}

//! Where the panel sends you.

use freshcoat_desktop::reveal;
use gpui::App;
use objc2_foundation::NSBundle;

use super::Goes;

const WALLPAPER: &str = "x-apple.systempreferences:com.apple.Wallpaper-Settings.extension";
const EXTENSIONS: &str = "x-apple.systempreferences:com.apple.LoginItems-Settings.extension?ExtensionItems";

pub fn open(to: Goes, cx: &mut App) {
    match to {
        Goes::Wallpaper => cx.open_url(WALLPAPER),
        Goes::Extensions => cx.open_url(EXTENSIONS),
        Goes::ThisCopy => reveal(&[NSBundle::mainBundle().bundlePath().to_string().into()]),
        Goes::Copy(app) => reveal(&[app]),
    }
}

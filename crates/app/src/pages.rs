//! Which page a route opens.

use freshcoat_home::HomePage;
use freshcoat_library::LibraryPage;
use freshcoat_model::{Navigator, Route, WallpaperModel};
use freshcoat_shuffle::{PhotoPage, ShufflePage};
use freshcoat_stage::StagePage;
use freshcoat_studio::StudioPage;
use freshcoat_styles::StylesPage;
use gpui::{AnyView, App, AppContext, Entity, Window};

use crate::settings::SettingsPage;

/// What pages do through another page's crate, which they can't reach themselves.
pub fn introduce(cx: &mut App) {
    freshcoat_screens::init(cx);
}

pub fn make(route: &Route, model: &Entity<WallpaperModel>, navigator: &Entity<Navigator>, window: &mut Window, cx: &mut App) -> AnyView {
    let (model, navigator) = (model.clone(), navigator.clone());
    match route {
        Route::Home => cx.new(|cx| HomePage::new(model, navigator, window, cx)).into(),
        Route::Library(_) => cx.new(|cx| LibraryPage::new(model, navigator, window, cx)).into(),
        Route::Collection(id) => cx.new(|cx| StagePage::new(model, navigator, id.clone(), window, cx)).into(),
        Route::Shuffle => cx.new(|cx| ShufflePage::new(model, navigator, window, cx)).into(),
        Route::Photo => cx.new(|cx| PhotoPage::new(model, navigator, window, cx)).into(),
        Route::Studio => cx.new(|cx| StudioPage::new(model, navigator, window, cx)).into(),
        Route::Styles(_) => cx.new(|cx| StylesPage::new(model, navigator, window, cx)).into(),
        Route::Settings => cx.new(|cx| SettingsPage::new(model, navigator, window, cx)).into(),
    }
}

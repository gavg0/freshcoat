//! Which app a picture on the desktop belongs to, going by the folder it lies in.

use std::path::{Component, Path};

use objc2_app_kit::NSWorkspace;
use objc2_foundation::NSString;

/// None for macOS's own pictures, for Freshcoat's, and for files that could be anybody's.
pub(crate) fn app_of(file: &Path, library: &Path) -> Option<String> {
    if file.starts_with(library) {
        return None;
    }
    let folder = folder_of(file, &std::env::home_dir()?)?;
    Some(name_of(&folder).unwrap_or(folder))
}

/// The app's own folder in your library, called after the app or its id.
fn folder_of(file: &Path, home: &Path) -> Option<String> {
    let rest = file.strip_prefix(home.join("Library")).ok()?;
    let rest = rest.strip_prefix("Application Support").or_else(|_| rest.strip_prefix("Containers")).ok()?;
    let mut parts = rest.components();
    let (Some(Component::Normal(folder)), Some(_)) = (parts.next(), parts.next()) else { return None };
    let folder = folder.to_str()?;
    // Where macOS keeps what you pick in System Settings.
    (!folder.starts_with("com.apple.")).then(|| folder.to_owned())
}

/// What the app with this id is called on this Mac.
fn name_of(id: &str) -> Option<String> {
    let app = NSWorkspace::sharedWorkspace().URLForApplicationWithBundleIdentifier(&NSString::from_str(id))?.to_file_path()?;
    Some(app.file_stem()?.to_str()?.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_is_known_by_its_folder() {
        let folder = |file: &str| folder_of(Path::new(file), Path::new("/Users/you"));
        assert_eq!(folder("/Users/you/Library/Application Support/Bright Walls/now/1.png").as_deref(), Some("Bright Walls"));
        assert_eq!(folder("/Users/you/Library/Containers/org.example.walls/Data/1.png").as_deref(), Some("org.example.walls"));
        for file in [
            // What you pick in System Settings, and macOS's own.
            "/Users/you/Library/Containers/com.apple.wallpaper.extension.image/Data/1.heic",
            "/Users/you/Library/Application Support/com.apple.mobileAssetDesktop/Peak.heic",
            "/System/Library/Desktop Pictures/Peak.heic",
            // Could be anybody's.
            "/Users/you/Pictures/Holiday.jpg",
            "/Users/you/Library/Application Support/1.png",
            "/Users/you/Library/Caches/Bright Walls/1.png",
            "/Library/Application Support/Bright Walls/1.png",
            "/Users/me/Library/Application Support/Bright Walls/1.png",
        ] {
            assert_eq!(folder(file), None, "{file}");
        }
    }

    #[test]
    fn an_id_becomes_the_name_of_its_app() {
        assert_eq!(name_of("com.apple.finder").as_deref(), Some("Finder"));
        assert_eq!(name_of("org.example.walls"), None);
        let home = std::env::home_dir().unwrap();
        let file = |rest: &str| home.join("Library/Application Support").join(rest);
        assert_eq!(app_of(&file("org.example.walls/1.png"), Path::new("/library")).as_deref(), Some("org.example.walls"));
        // A photo in Freshcoat's own library, picked in System Settings.
        assert_eq!(app_of(&file("Freshcoat/photos/1.png"), &file("Freshcoat")), None);
    }
}

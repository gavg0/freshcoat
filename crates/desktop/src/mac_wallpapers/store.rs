use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
};

use super::catalog::{DefaultWallpaper, MadesktopInfo, WallpaperCatalogAsset, stem};
use crate::plist::{self, Value};

/// Every built-in wallpaper, the image file of the ones on this Mac, and a preview file for each.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DefaultWallpaperScan {
    pub items: Vec<DefaultWallpaper>,
    /// Image file by wallpaper ID, for the ones on this Mac.
    pub files: HashMap<String, PathBuf>,
    /// macOS's thumbnail, or the image itself when it has none.
    pub previews: HashMap<String, PathBuf>,
    /// The ones Freshcoat downloaded, which `DefaultWallpaperStore::remove_download` can remove, with their size in bytes.
    pub downloads: HashMap<String, u64>,
}

impl DefaultWallpaperScan {
    pub fn file<'a>(&'a self, item: &'a DefaultWallpaper) -> Option<&'a Path> {
        item.bundled_file.as_ref().or_else(|| self.files.get(&item.id)).map(PathBuf::as_path)
    }

    /// The image of a wallpaper that is still there now.
    pub fn file_for(&self, id: &str) -> Option<&Path> {
        let item = self.items.iter().find(|item| item.id == id);
        let file = item.map_or_else(|| self.files.get(id).map(PathBuf::as_path), |item| self.file(item));
        file.filter(|file| file.exists())
    }
}

/// Where macOS keeps them. `/System/Library/Desktop Pictures` holds a small `.madesktop` for each downloadable wallpaper and
/// a thumbnail, but not the image. Images macOS already downloaded are in `AssetsV2/<hash>.asset/AssetData`.
/// Only read; nothing here writes to system folders.
#[derive(Clone, Debug)]
pub struct SystemFolders {
    pub pictures: PathBuf,
    pub assets: PathBuf,
    /// Where macOS keeps the ones you picked in System Settings since macOS 14: `<ID>.heic`.
    pub user: Option<PathBuf>,
}

impl Default for SystemFolders {
    fn default() -> Self {
        Self {
            pictures: "/System/Library/Desktop Pictures".into(),
            assets: "/System/Library/AssetsV2/com_apple_MobileAsset_DesktopPicture".into(),
            user: std::env::home_dir().map(|home| home.join("Library/Application Support/com.apple.mobileAssetDesktop")),
        }
    }
}

pub struct DefaultWallpaperStore;

impl DefaultWallpaperStore {
    /// Subfolder of the library that holds downloaded macOS wallpapers.
    pub const DOWNLOAD_FOLDER: &'static str = "macOS";

    /// Slow (reads a few hundred small files): call it off the main thread. `storage` is the library's folder.
    pub fn scan(storage: &Path, system: &SystemFolders) -> DefaultWallpaperScan {
        let top = entries(&system.pictures);
        let madesktops = top.iter().filter(|file| has_ending(file, "madesktop"));
        let madesktops = madesktops.filter_map(|file| MadesktopInfo::parse(&fs::read(file).ok()?)).collect();
        let mut plain = top.clone();
        plain.extend(entries(&system.pictures.join("Solid Colors")));
        plain.retain(|file| is_image(file));
        let order = plist::read(&system.pictures.join(".orderedPictures.plist"));
        let order = order.as_ref().and_then(Value::list).unwrap_or_default();
        let order: Vec<String> = order.iter().filter_map(|name| Some(name.text()?.to_owned())).collect();
        let catalog = fs::read(system.assets.join("com_apple_MobileAsset_DesktopPicture.xml")).unwrap_or_default();
        let catalog = WallpaperCatalogAsset::parse_catalog(&catalog);
        let items = DefaultWallpaper::merge(madesktops, &plain, &catalog, &order, &system.pictures.join(".thumbnails"));

        let mut files = HashMap::new();
        let mut downloads = HashMap::new();
        for file in entries(&storage.join(Self::DOWNLOAD_FOLDER)).into_iter().filter(|file| is_image(file)) {
            downloads.insert(stem(&file), fs::metadata(&file).map_or(0, |data| data.len()));
            files.insert(stem(&file), file);
        }
        for file in system.user.as_deref().map(entries).unwrap_or_default().into_iter().filter(|file| is_image(file)) {
            files.insert(stem(&file), file);
        }
        // macOS's own: <hash>.asset/Info.plist names the picture, the image is in AssetData. These win.
        for asset in entries(&system.assets).into_iter().filter(|file| has_ending(file, "asset")) {
            if let (Some(id), Some(image)) = (asset_id(&asset), image_in(&asset.join("AssetData"))) {
                files.insert(id, image);
            }
        }
        let preview = |item: &DefaultWallpaper| {
            let there = item.thumbnail.as_ref().filter(|file| file.exists());
            Some((item.id.clone(), there.or(item.bundled_file.as_ref()).or_else(|| files.get(&item.id))?.clone()))
        };
        let previews = items.iter().filter_map(preview).collect();
        DefaultWallpaperScan { items, files, previews, downloads }
    }

    /// Removes a wallpaper Freshcoat downloaded and says how many bytes that freed. Copies macOS itself keeps stay.
    pub fn remove_download(id: &str, storage: &Path) -> io::Result<u64> {
        let mut freed = 0;
        for file in entries(&storage.join(Self::DOWNLOAD_FOLDER)).into_iter().filter(|file| is_image(file) && stem(file) == id) {
            let size = fs::metadata(&file)?.len();
            fs::remove_file(&file)?;
            freed += size;
        }
        Ok(freed)
    }
}

fn asset_id(asset: &Path) -> Option<String> {
    let info = plist::read(&asset.join("Info.plist"))?;
    Some(info.dict()?.get("MobileAssetProperties")?.dict()?.get("DesktopPictureID")?.text()?.to_owned())
}

/// Sorted, so the same folder always gives the same answer.
fn entries(folder: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
    files.sort();
    files
}

pub(super) fn image_in(folder: &Path) -> Option<PathBuf> {
    entries(folder).into_iter().find(|file| is_image(file))
}

fn has_ending(file: &Path, ending: &str) -> bool {
    file.extension().is_some_and(|found| found == ending)
}

/// What macOS can show as a desktop picture and ImageIO can read.
fn is_image(file: &Path) -> bool {
    const ENDINGS: [&str; 10] = ["jpg", "jpeg", "png", "heic", "heif", "tif", "tiff", "gif", "bmp", "webp"];
    let is_hidden = file.file_name().is_some_and(|name| name.to_string_lossy().starts_with('.'));
    !is_hidden && file.extension().is_some_and(|ending| ENDINGS.contains(&ending.to_string_lossy().to_lowercase().as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        plist::tests::{dict, text, written},
        testing::scratch,
    };

    fn put(file: PathBuf, data: &[u8]) {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, data).unwrap();
    }

    fn fake_system(dir: &Path) -> SystemFolders {
        let system = SystemFolders { pictures: dir.join("Desktop Pictures"), assets: dir.join("Assets"), user: Some(dir.join("User")) };
        put(system.pictures.join("Mac Blue.heic"), &[1; 4]);
        put(system.pictures.join("Peak.madesktop"), &written(&dict([("mobileAssetID", text("Peak")), ("isDynamic", Value::Bool(true))])));
        system
    }

    #[test]
    fn scans_fake_system_folders() {
        let dir = scratch("scan");
        let system = fake_system(&dir);
        let asset = system.assets.join("abc.asset");
        put(asset.join("AssetData/Peak.heic"), &[1; 4]);
        let properties = Value::Dict(dict([("DesktopPictureID", text("Peak"))]));
        put(asset.join("Info.plist"), &written(&dict([("MobileAssetProperties", properties)])));

        let scan = DefaultWallpaperStore::scan(&dir.join("Library"), &system);
        assert_eq!(scan.items.iter().map(|item| item.id.as_str()).collect::<Vec<_>>(), ["Mac Blue", "Peak"]);
        let peak = &scan.items[1];
        assert!(peak.is_dynamic && peak.bundled_file.is_none());
        assert_eq!(scan.file(peak), Some(&*asset.join("AssetData/Peak.heic")));
        assert_eq!(scan.file_for("Peak"), scan.file(peak));
        assert_eq!(scan.previews["Mac Blue"], system.pictures.join("Mac Blue.heic"));
        assert!(scan.downloads.is_empty() && scan.file_for("Dome").is_none());
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_download_can_be_removed_and_nothing_else() {
        let dir = scratch("remove");
        let (system, library) = (fake_system(&dir), dir.join("Library"));
        put(library.join("macOS/Peak.heic"), &[1; 40]);
        put(library.join("macOS/Dome.heic"), &[1; 8]);
        put(system.user.clone().unwrap().join("Dome.heic"), &[1; 8]);
        let scan = DefaultWallpaperStore::scan(&library, &system);
        assert_eq!(scan.downloads, HashMap::from([("Peak".to_owned(), 40), ("Dome".to_owned(), 8)]));

        assert_eq!(DefaultWallpaperStore::remove_download("Peak", &library).unwrap(), 40);
        assert_eq!(DefaultWallpaperStore::remove_download("../macOS/Dome", &library).unwrap(), 0);
        assert_eq!(DefaultWallpaperStore::remove_download("Mac Blue", &library).unwrap(), 0);
        assert_eq!(DefaultWallpaperStore::remove_download("Dome", &library).unwrap(), 8);
        let scan = DefaultWallpaperStore::scan(&library, &system);
        assert!(scan.downloads.is_empty() && scan.file_for("Peak").is_none());
        // macOS keeps its own copy.
        assert!(scan.file_for("Dome").is_some() && scan.file_for("Mac Blue").is_some());
        assert_eq!(DefaultWallpaperStore::remove_download("Peak", &dir.join("nowhere")).unwrap(), 0);
        fs::remove_dir_all(dir).ok();
    }
}

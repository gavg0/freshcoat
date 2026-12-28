use std::{
    collections::{HashMap, HashSet, hash_map::Entry},
    path::{Path, PathBuf},
};

use crate::plist::{self, Value};

/// A downloadable macOS wallpaper, from macOS's own catalog (`com_apple_MobileAsset_DesktopPicture.xml`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WallpaperCatalogAsset {
    /// `DesktopPictureID`, also the file name inside the download ("Big Sur" is `Big Sur.heic`).
    pub id: String,
    pub url: String,
    pub sha1: Vec<u8>,
    pub download_size: u64,
}

impl WallpaperCatalogAsset {
    /// Reads the catalog. Entries without an https address or a checksum are skipped; the first entry of an ID wins (the
    /// catalog lists each once today).
    pub fn parse_catalog(data: &[u8]) -> Vec<Self> {
        let Some(catalog) = plist::parse(data) else { return Vec::new() };
        let assets = catalog.dict().and_then(|catalog| catalog.get("Assets")?.list()).unwrap_or_default();
        let mut seen = HashSet::new();
        assets.iter().filter_map(Self::parse).filter(|asset| seen.insert(asset.id.clone())).collect()
    }

    fn parse(entry: &Value) -> Option<Self> {
        let entry = entry.dict()?;
        let id = entry.get("DesktopPictureID")?.text()?;
        let url = format!("{}{}", entry.get("__BaseURL")?.text()?, entry.get("__RelativePath")?.text()?);
        // The ID becomes a file name.
        let is_safe = !id.is_empty() && !id.starts_with('.') && !id.contains('/') && url.starts_with("https://");
        is_safe.then_some(Self {
            id: id.to_owned(),
            url,
            sha1: entry.get("_Measurement")?.data()?.to_vec(),
            download_size: entry.get("_DownloadSize").and_then(Value::int).and_then(|size| u64::try_from(size).ok()).unwrap_or(0),
        })
    }
}

/// What a `.madesktop` file says: the small property list macOS keeps for each built-in wallpaper whose image is
/// downloaded on demand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MadesktopInfo {
    pub asset_id: String,
    pub thumbnail_path: Option<PathBuf>,
    pub is_dynamic: bool,
    pub is_solar: bool,
}

impl MadesktopInfo {
    pub fn parse(data: &[u8]) -> Option<Self> {
        let info = plist::parse(data)?;
        let info = info.dict()?;
        let says = |key: &str| info.get(key).and_then(Value::bool).unwrap_or(false);
        Some(Self {
            asset_id: info.get("mobileAssetID")?.text()?.to_owned(),
            thumbnail_path: info.get("thumbnailPath").and_then(Value::text).map(PathBuf::from),
            is_dynamic: says("isDynamic"),
            is_solar: says("isSolar"),
        })
    }
}

/// One of macOS's built-in wallpapers, wherever its image is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefaultWallpaper {
    /// The asset ID or file stem: "Big Sur", "Mac Blue".
    pub id: String,
    pub title: String,
    /// The image if it ships inside macOS (a plain `.heic` or `.png`), None when it must be downloaded first.
    pub bundled_file: Option<PathBuf>,
    pub thumbnail: Option<PathBuf>,
    pub is_dynamic: bool,
    pub is_solar: bool,
    /// There when the catalog offers a download.
    pub download: Option<WallpaperCatalogAsset>,
}

impl DefaultWallpaper {
    /// "hello Blue" is "Hello Blue".
    pub fn title_for(id: &str) -> String {
        let mut letters = id.chars();
        letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
    }

    /// Combines what is on disk (`.madesktop` files, plain image files) with the catalog into one list. `order` is macOS's
    /// own order (`.orderedPictures.plist`, file names); the rest follow alphabetically.
    pub fn merge(
        madesktops: Vec<MadesktopInfo>,
        plain_images: &[PathBuf],
        catalog: &[WallpaperCatalogAsset],
        order: &[String],
        thumbnail_folder: &Path,
    ) -> Vec<Self> {
        let mut downloads = HashMap::new();
        for asset in catalog {
            downloads.entry(asset.id.as_str()).or_insert(asset);
        }
        let plain = |id: &str| Self {
            id: id.to_owned(),
            title: Self::title_for(id),
            bundled_file: None,
            thumbnail: Some(thumbnail_folder.join(format!("{id}.heic"))),
            is_dynamic: false,
            is_solar: false,
            download: None,
        };
        let mut by_id: HashMap<String, Self> = HashMap::new();
        for info in madesktops {
            let mut item = plain(&info.asset_id);
            item.thumbnail = info.thumbnail_path.or(item.thumbnail);
            item.is_dynamic = info.is_dynamic;
            item.is_solar = info.is_solar;
            item.download = downloads.get(info.asset_id.as_str()).map(|asset| (*asset).clone());
            by_id.insert(info.asset_id, item);
        }
        for file in plain_images {
            if let Entry::Vacant(free) = by_id.entry(stem(file)) {
                let item = Self { bundled_file: Some(file.clone()), ..plain(free.key()) };
                free.insert(item);
            }
        }
        // Catalog entries with no `.madesktop` still work: they download like the others.
        for asset in catalog {
            if let Entry::Vacant(free) = by_id.entry(asset.id.clone()) {
                free.insert(Self { download: Some(asset.clone()), ..plain(&asset.id) });
            }
        }
        let mut rank = HashMap::new();
        for (place, name) in order.iter().enumerate() {
            rank.entry(stem(Path::new(name))).or_insert(place);
        }
        let mut items: Vec<Self> = by_id.into_values().collect();
        items.sort_by_cached_key(|item| (rank.get(&item.id).copied().unwrap_or(usize::MAX), item.title.to_lowercase(), item.id.clone()));
        items
    }
}

pub(super) fn stem(file: &Path) -> String {
    file.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plist::{
        Dict,
        tests::{dict, text, written},
    };

    fn entry(id: &str, path: &str, base: &str) -> Dict {
        dict([
            ("DesktopPictureID", text(id)),
            ("__BaseURL", text(base)),
            ("__RelativePath", text(path)),
            ("_Measurement", Value::Data(vec![1, 2, 3])),
            ("_DownloadSize", Value::Int(1234)),
        ])
    }

    const APPLE: &str = "https://updates.cdn-apple.com/x/";

    fn catalog(entries: Vec<Dict>) -> Vec<WallpaperCatalogAsset> {
        let assets = Value::List(entries.into_iter().map(Value::Dict).collect());
        WallpaperCatalogAsset::parse_catalog(&written(&dict([("Assets", assets)])))
    }

    fn ids<'a>(items: impl IntoIterator<Item = &'a String>) -> Vec<&'a str> {
        items.into_iter().map(String::as_str).collect()
    }

    #[test]
    fn catalog_lists_downloads() {
        let assets = catalog(vec![entry("Big Sur", "big.zip", APPLE), entry("Peak", "a.zip", APPLE)]);
        assert_eq!(ids(assets.iter().map(|asset| &asset.id)), ["Big Sur", "Peak"]);
        assert_eq!(assets[0].url, "https://updates.cdn-apple.com/x/big.zip");
        assert_eq!((assets[0].download_size, &assets[0].sha1[..]), (1234, &[1, 2, 3][..]));
    }

    #[test]
    fn catalog_skips_unsafe_entries_and_duplicates() {
        let mut no_checksum = entry("Dome", "a.zip", APPLE);
        no_checksum.remove("_Measurement");
        let assets = catalog(vec![
            entry("Tree", "a.zip", "http://example.com/"),
            no_checksum,
            entry("../../elsewhere", "a.zip", APPLE),
            entry("Valley", "first.zip", APPLE),
            entry("Valley", "second.zip", APPLE),
        ]);
        assert_eq!(ids(assets.iter().map(|asset| &asset.id)), ["Valley"]);
        assert!(assets[0].url.ends_with("/first.zip"));
    }

    #[test]
    fn a_broken_catalog_gives_nothing() {
        assert!(WallpaperCatalogAsset::parse_catalog(b"nope").is_empty());
        assert!(WallpaperCatalogAsset::parse_catalog(&written(&dict([("x", Value::Int(1))]))).is_empty());
    }

    #[test]
    fn parses_a_madesktop_file() {
        let thumbnail = "/System/Library/Desktop Pictures/.thumbnails/Big Sur.heic";
        let data = written(&dict([
            ("mobileAssetID", text("Big Sur")),
            ("thumbnailPath", text(thumbnail)),
            ("isDynamic", Value::Bool(true)),
            ("isSolar", Value::Bool(true)),
            ("width", Value::Real(6016.0)),
        ]));
        let expected =
            MadesktopInfo { asset_id: "Big Sur".into(), thumbnail_path: Some(thumbnail.into()), is_dynamic: true, is_solar: true };
        assert_eq!(MadesktopInfo::parse(&data), Some(expected));
        assert_eq!(MadesktopInfo::parse(b"nope"), None);
    }

    #[test]
    fn merge_follows_the_order_of_macos_then_the_alphabet() {
        let made = |id: &str, thumbnail: Option<&str>, is_solar: bool| MadesktopInfo {
            asset_id: id.into(),
            thumbnail_path: thumbnail.map(PathBuf::from),
            is_dynamic: true,
            is_solar,
        };
        let asset =
            |id: &str, size: u64| WallpaperCatalogAsset { id: id.into(), url: "https://a/b.zip".into(), sha1: vec![], download_size: size };
        let list = DefaultWallpaper::merge(
            vec![made("Peak", None, false), made("hello Blue", Some("/T/custom.heic"), false), made("Big Sur", None, true)],
            &["/D/Mac Blue.heic".into(), "/D/Big Sur.heic".into()],
            &[asset("Big Sur", 5), asset("Only In Catalog", 6)],
            &["Big Sur.madesktop".into(), "Mac Blue.heic".into()],
            Path::new("/T"),
        );
        assert_eq!(ids(list.iter().map(|item| &item.id)), ["Big Sur", "Mac Blue", "hello Blue", "Only In Catalog", "Peak"]);
        assert!(list[0].is_solar && list[0].is_dynamic);
        // A `.madesktop` wins over a plain file of the same name, and must be downloaded.
        assert_eq!(list[0].bundled_file, None);
        assert_eq!(list[0].download.as_ref().map(|asset| asset.download_size), Some(5));
        assert_eq!(list[0].thumbnail.as_deref(), Some(Path::new("/T/Big Sur.heic")));
        assert_eq!(list[1].bundled_file.as_deref(), Some(Path::new("/D/Mac Blue.heic")));
        assert_eq!(list[1].download, None);
        assert_eq!((list[2].title.as_str(), list[2].thumbnail.as_deref()), ("Hello Blue", Some(Path::new("/T/custom.heic"))));
        assert!(list[3].download.is_some() && list[3].bundled_file.is_none());
    }
}

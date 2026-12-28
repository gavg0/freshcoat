use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{notes, notes::Line, source::Source};

/// `0.5.1`
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    /// With or without the `v` of a tag. Anything else, `0.6.0-beta` included, is no version to offer.
    pub fn read(text: &str) -> Option<Self> {
        let mut parts = text.strip_prefix('v').unwrap_or(text).split('.').map(|part| {
            let is_number = !part.is_empty() && part.len() < 6 && part.bytes().all(|byte| byte.is_ascii_digit());
            is_number.then(|| part.parse().ok()).flatten()
        });
        let version = Self(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(version)
    }

    /// As `scripts/bundle.sh` counts them.
    pub fn build(self) -> u64 {
        u64::from(self.0) * 10_000 + u64::from(self.1) * 100 + u64::from(self.2)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

impl From<Version> for String {
    fn from(version: Version) -> Self {
        version.to_string()
    }
}

impl TryFrom<String> for Version {
    type Error = String;
    fn try_from(text: String) -> Result<Self, String> {
        Self::read(&text).ok_or_else(|| format!("{text} isn't a version"))
    }
}

/// A version somebody can get. Everything in it is only what the page says: what counts is proven once the file is here.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Release {
    pub version: Version,
    /// What is new.
    pub notes: Vec<Line>,
    pub(crate) file: String,
    pub(crate) signature: String,
    /// In bytes.
    pub size: u64,
}

/// Longer than Freshcoat will ever be. Nothing loads without an end.
pub(crate) const MOST: u64 = 400 << 20;

impl Release {
    /// What GitHub answers. None when there is nothing in it to update to, as while a release is being put together.
    pub(crate) fn read(answer: &[u8], source: &Source) -> Option<Self> {
        let answer: Value = serde_json::from_slice(answer).ok()?;
        if ["draft", "prerelease"].iter().any(|key| answer[*key].as_bool() == Some(true)) {
            return None;
        }
        let version = Version::read(answer["tag_name"].as_str()?)?;
        let name = format!("Freshcoat-{version}.zip");
        let assets = answer["assets"].as_array()?;
        let asset = |name: &str| assets.iter().find(|asset| asset["name"].as_str() == Some(name));
        let address = |asset: &Value| asset["browser_download_url"].as_str().filter(|url| url.starts_with(source.files)).map(str::to_owned);
        let file = asset(&name)?;
        let size = file["size"].as_u64().filter(|size| (1..=MOST).contains(size))?;
        let signature = address(asset(&format!("{name}.minisig"))?)?;
        Some(Self { version, notes: notes::read(answer["body"].as_str().unwrap_or_default()), file: address(file)?, signature, size })
    }

    /// Made up, for the lab and for tests.
    pub fn made_up(version: Version, notes: &str) -> Self {
        Self { version, notes: notes::read(notes), file: String::new(), signature: String::new(), size: 24_000_000 }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const GITHUB: Source = Source {
        latest: "",
        files: "https://github.com/gavg0/freshcoat/releases/download/",
        key: "",
        certificate: None,
        is_rehearsal: false,
    };

    fn answer() -> Value {
        let file = |name: &str, size: u64| json!({ "name": name, "size": size, "browser_download_url": format!("https://github.com/gavg0/freshcoat/releases/download/v0.5.1/{name}") });
        json!({
            "tag_name": "v0.5.1", "draft": false, "prerelease": false, "body": "- A new shape",
            "assets": [file("Freshcoat-0.5.1.dmg", 30), file("Freshcoat-0.5.1.zip", 20), file("Freshcoat-0.5.1.zip.minisig", 1)],
        })
    }

    fn read(answer: &Value) -> Option<Release> {
        Release::read(answer.to_string().as_bytes(), &GITHUB)
    }

    #[test]
    fn versions() {
        assert_eq!(Version::read("v0.5.1"), Some(Version(0, 5, 1)));
        for odd in ["", "v", "0.5", "0.5.1.2", "0.5.1-beta", "0.5.x", "+1.0.0", "0. 5.1", "99999999999.0.0", "vv1.0.0"] {
            assert_eq!(Version::read(odd), None, "{odd}");
        }
        assert!(Version(0, 10, 0) > Version(0, 9, 9));
        assert_eq!((Version(0, 4, 0).build(), Version(1, 2, 3).build()), (400, 10203));
    }

    #[test]
    fn a_release() {
        let release = read(&answer()).unwrap();
        assert_eq!((release.version, release.size), (Version(0, 5, 1), 20));
        assert!(release.file.ends_with("/v0.5.1/Freshcoat-0.5.1.zip") && release.signature.ends_with(".zip.minisig"));
        assert_eq!(release.notes, [Line::Item("A new shape".into())]);
        let again: Release = serde_json::from_str(&serde_json::to_string(&release).unwrap()).unwrap();
        assert_eq!(again, release);
    }

    #[test]
    fn no_release_to_offer() {
        type Change = fn(&mut Value);
        let changes: [(&str, Change); 9] = [
            ("a draft", |answer| answer["draft"] = true.into()),
            ("a beta", |answer| answer["prerelease"] = true.into()),
            ("an odd tag", |answer| answer["tag_name"] = "nightly".into()),
            ("nothing attached yet", |answer| answer["assets"] = json!([])),
            ("not signed", |answer| _ = answer["assets"].as_array_mut().unwrap().pop()),
            ("no file for this version", |answer| answer["tag_name"] = "v0.5.2".into()),
            ("a file from elsewhere", |answer| {
                answer["assets"][1]["browser_download_url"] = "https://example.com/Freshcoat-0.5.1.zip".into()
            }),
            ("a signature from elsewhere", |answer| answer["assets"][2]["browser_download_url"] = "http://github.com/a.minisig".into()),
            ("a file without an end", |answer| answer["assets"][1]["size"] = (MOST + 1).into()),
        ];
        for (what, change) in changes {
            let mut answer = answer();
            change(&mut answer);
            assert_eq!(read(&answer), None, "{what}");
        }
        assert_eq!(Release::read(b"<html>", &GITHUB), None);
        assert_eq!(Release::read(b"{}", &GITHUB), None);
    }
}

/// Freshcoat's page. The only place its address is written in.
pub const PAGE: &str = "https://freshcoat.art";

/// The public half of the key that releases are signed with. Whoever has the other half can give every Freshcoat out there a
/// new version, so it never comes near this repository: `scripts/RELEASE.md`. None in a fork: its copies ask nobody.
const KEY: Option<&str> = Some("RWQgP/XyFjBh5GsTb4b4r0cxEXr7wkPcd+tminyfnqgNBHbWK1hnx3Sl");

/// The certificate that every release is signed with, as macOS writes it down: the forty characters after
/// `certificate leaf = H`. A copy signed with another one was built by somebody else and leaves itself alone.
const CERTIFICATE: Option<&str> = Some("c0f66f6a19608932628d2596f929868f73f35efe");

/// Where newer versions come from, and whose they have to be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Source {
    pub latest: &'static str,
    /// How the address of every file of a release begins.
    pub files: &'static str,
    pub key: &'static str,
    /// None: any certificate will do.
    pub certificate: Option<&'static str>,
    /// A try-out with made-up releases from this Mac. `scripts/try-update.py` builds one.
    pub is_rehearsal: bool,
}

impl Source {
    pub fn of_this_build() -> Option<Self> {
        rehearsal().or(official())
    }
}

fn official() -> Option<Source> {
    Some(Source {
        latest: "https://api.github.com/repos/gavg0/freshcoat/releases/latest",
        files: "https://github.com/gavg0/freshcoat/releases/download/",
        key: KEY?,
        certificate: Some(CERTIFICATE?),
        is_rehearsal: false,
    })
}

/// Only in a debug build, and only from this Mac. A release has no way to be told another address or another key.
#[cfg(debug_assertions)]
fn rehearsal() -> Option<Source> {
    let (Some(from), Some(key)) = (option_env!("FRESHCOAT_TRY_FROM"), option_env!("FRESHCOAT_TRY_KEY")) else { return None };
    let files = "http://127.0.0.1:";
    from.starts_with(files).then_some(Source { latest: from, files, key, certificate: None, is_rehearsal: true })
}

#[cfg(not(debug_assertions))]
fn rehearsal() -> Option<Source> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_and_the_certificate_are_some() {
        if let Some(key) = KEY {
            minisign_verify::PublicKey::from_base64(key).expect("a public key, in one line, without the comment above it");
        }
        if let Some(hash) = CERTIFICATE {
            assert!(hash.len() == 40 && hash.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')), "{hash}");
        }
        assert_eq!(KEY.is_some(), CERTIFICATE.is_some(), "one without the other updates nobody");
    }
}

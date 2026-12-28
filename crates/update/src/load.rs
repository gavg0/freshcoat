//! Asking GitHub and loading what it has.

use std::{fs, path::Path};

use freshcoat_desktop::{DownloadError, Fetching};

use crate::{
    proof::Failure,
    release::{MOST, Release},
    source::Source,
};

/// Why it isn't known whether there is a newer version. Each of them is an ordinary day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoAnswer {
    NoConnection,
    /// No release is there, or none that is complete.
    Nothing,
    /// GitHub answers only so many questions an hour from one address, which many Macs may share.
    Later,
    /// This copy asks nobody.
    NotAsked,
}

/// The newest release, whatever version this is.
pub async fn latest() -> Result<Release, NoAnswer> {
    ask(&Source::of_this_build().ok_or(NoAnswer::NotAsked)?).await
}

pub(crate) async fn ask(source: &Source) -> Result<Release, NoAnswer> {
    let file = std::env::temp_dir().join(format!("freshcoat-latest-{}.json", std::process::id()));
    let answer = Fetching::new(source.latest, "application/vnd.github+json", file.clone(), 2 << 20).follow(|_| {}).await;
    let answer = answer.map(|()| fs::read(&file).unwrap_or_default());
    fs::remove_file(&file).ok();
    match answer {
        Ok(answer) => Release::read(&answer, source).ok_or(NoAnswer::Nothing),
        // Also while there is no repository of that name.
        Err(DownloadError::BadResponse(404)) => Err(NoAnswer::Nothing),
        Err(DownloadError::NoConnection) => Err(NoAnswer::NoConnection),
        Err(_) => Err(NoAnswer::Later),
    }
}

/// Loads the new version and its signature. The connection was there when this began.
pub(crate) async fn load(release: &Release, file: &Path, signature: &Path, loaded: impl Fn(f64)) -> Result<(), Failure> {
    let failed = |error| match error {
        DownloadError::NoConnection => Failure::BrokeOff,
        DownloadError::BadResponse(code) => Failure::Server(code),
        // Longer than it said.
        DownloadError::ChecksumMismatch => Failure::NotOurs,
        error => Failure::NotLoaded(error.to_string()),
    };
    Fetching::new(&release.signature, "application/octet-stream", signature.to_owned(), 64 << 10).follow(|_| {}).await.map_err(failed)?;
    let most = release.size.min(MOST);
    Fetching::new(&release.file, "application/octet-stream", file.to_owned(), most).follow(loaded).await.map_err(failed)
}

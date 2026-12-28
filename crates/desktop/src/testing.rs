use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

/// A new folder under `target/lab/desktop`, the only place tests write to.
pub(crate) fn scratch(name: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let lab = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/lab/desktop");
    let folder = lab.join(format!("{name}-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&folder).expect("a folder for this test");
    folder.canonicalize().expect("a folder for this test")
}

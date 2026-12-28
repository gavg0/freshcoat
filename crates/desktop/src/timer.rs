use std::{cell::RefCell, fs::OpenOptions, os::fd::AsRawFd, os::unix::fs::OpenOptionsExt, path::Path, time::Duration};

use block2::RcBlock;
use dispatch2::{
    _dispatch_source_type_timer, _dispatch_source_type_vnode, DispatchObject, DispatchQueue, DispatchRetained, DispatchSource,
    DispatchTime, dispatch_source_vnode_flags_t,
};
use jiff::Timestamp;

/// A dispatch source on the main queue, ended when dropped.
struct Source(DispatchRetained<DispatchSource>);

impl Source {
    fn start(source: DispatchRetained<DispatchSource>, action: impl Fn() + 'static) -> Self {
        let block = RcBlock::new(action);
        // SAFETY: the source copies the block. It runs and is let go of on the main queue, where all of this is used.
        unsafe { source.set_event_handler_with_block(RcBlock::as_ptr(&block)) };
        source.resume();
        Self(source)
    }

    fn timer(at: DispatchTime, leeway: Duration, action: impl Fn() + 'static) -> Self {
        // SAFETY: a timer needs neither handle nor mask.
        let source = unsafe { DispatchSource::new((&raw const _dispatch_source_type_timer).cast_mut(), 0, 0, Some(DispatchQueue::main())) };
        source.set_timer(at, u64::MAX, nanos(leeway) as u64);
        Self::start(source, action)
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

fn nanos(span: Duration) -> i64 {
    i64::try_from(span.as_nanos()).unwrap_or(i64::MAX)
}

/// Rings by the wall clock, so sleep and a changed clock don't move it.
#[derive(Default)]
pub(crate) struct WallAlarm(RefCell<Option<Source>>);

impl WallAlarm {
    /// Replaces the last one. None turns it off.
    pub fn set(&self, date: Option<Timestamp>, action: impl Fn() + 'static) {
        let source = date.map(|date| {
            let wait = Duration::try_from(date.duration_since(Timestamp::now())).unwrap_or_default();
            Source::timer(DispatchTime::WALLTIME_NOW.time(nanos(wait)), Duration::from_millis(50), action)
        });
        self.0.replace(source);
    }
}

/// Calls once after a while, unless it is dropped first.
pub(crate) struct Delay(#[expect(dead_code, reason = "held for its drop")] Source);

impl Delay {
    pub fn new(wait: Duration, action: impl Fn() + 'static) -> Self {
        Self(Source::timer(DispatchTime::NOW.time(nanos(wait)), Duration::from_millis(10), action))
    }
}

/// Calls back on the main thread when something in one of the folders is added, replaced or removed.
pub struct FolderWatcher(#[expect(dead_code, reason = "held for its drop")] Vec<Source>);

impl FolderWatcher {
    /// Folders that aren't there yet are made. One that can't be opened isn't watched.
    pub fn new(folders: &[&Path], changed: impl Fn() + Clone + 'static) -> Self {
        Self(folders.iter().filter_map(|folder| Self::watch(folder, changed.clone())).collect())
    }

    /// For what is written into files in place, which their folder doesn't hear of. Only plain ones.
    pub fn files(files: &[std::path::PathBuf], changed: impl Fn() + Clone + 'static) -> Self {
        let plain = files.iter().filter(|file| file.symlink_metadata().is_ok_and(|about| about.is_file()));
        Self(plain.filter_map(|file| Self::open(file, changed.clone())).collect())
    }

    fn watch(folder: &Path, changed: impl Fn() + 'static) -> Option<Source> {
        std::fs::create_dir_all(folder).ok()?;
        Self::open(folder, changed)
    }

    fn open(path: &Path, changed: impl Fn() + 'static) -> Option<Source> {
        let file = OpenOptions::new().read(true).custom_flags(libc::O_EVTONLY).open(path).ok()?;
        type Flags = dispatch_source_vnode_flags_t;
        let mask = Flags::DISPATCH_VNODE_WRITE.0 | Flags::DISPATCH_VNODE_RENAME.0 | Flags::DISPATCH_VNODE_DELETE.0;
        // SAFETY: the descriptor stays open until the source was cancelled: its cancel handler owns the file.
        let source = unsafe {
            let kind = (&raw const _dispatch_source_type_vnode).cast_mut();
            DispatchSource::new(kind, file.as_raw_fd() as usize, mask as usize, Some(DispatchQueue::main()))
        };
        let file = RefCell::new(Some(file));
        let close = RcBlock::new(move || drop(file.take()));
        // SAFETY: the source copies the block and runs it once, on the main queue.
        unsafe { source.set_cancel_handler_with_block(RcBlock::as_ptr(&close)) };
        Some(Source::start(source, changed))
    }
}

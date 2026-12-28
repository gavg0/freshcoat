//! Loading a file from an address, with macOS's own network code.

use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

use async_channel::{Receiver, Sender};
use objc2::{AnyThread, DefinedClass, define_class, msg_send, rc::Retained, runtime::ProtocolObject};
use objc2_foundation::{
    NSError, NSHTTPURLResponse, NSMutableURLRequest, NSObject, NSObjectProtocol, NSString, NSURL, NSURLErrorCannotConnectToHost,
    NSURLErrorCannotFindHost, NSURLErrorDNSLookupFailed, NSURLErrorDomain, NSURLErrorNetworkConnectionLost,
    NSURLErrorNotConnectedToInternet, NSURLErrorTimedOut, NSURLSession, NSURLSessionConfiguration, NSURLSessionDelegate,
    NSURLSessionDownloadDelegate, NSURLSessionDownloadTask, NSURLSessionTask, NSURLSessionTaskDelegate,
};

use crate::{
    mac_wallpapers::{DownloadError, move_file},
    real::RealMac,
};

/// What a download says while it runs. The first `Done` is the end.
pub enum Step {
    /// 0 to 1
    Loaded(f64),
    Done(Result<(), DownloadError>),
}

struct Ivars {
    target: PathBuf,
    /// In bytes.
    most: u64,
    tell: Sender<Step>,
    /// Half percents that were told.
    told: AtomicU64,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and nothing here implements Drop. The session calls it from one
    // queue, one call after another.
    #[unsafe(super(NSObject))]
    #[name = "FreshcoatDownload"]
    #[ivars = Ivars]
    struct Follower;

    unsafe impl NSObjectProtocol for Follower {}
    unsafe impl NSURLSessionDelegate for Follower {}

    unsafe impl NSURLSessionTaskDelegate for Follower {
        #[unsafe(method(URLSession:task:didCompleteWithError:))]
        fn completed(&self, _: &NSURLSession, _: &NSURLSessionTask, error: Option<&NSError>) {
            // Without an error the file was there first, and that ended it.
            if let Some(error) = error {
                self.finish(Err(reason(error)));
            }
        }
    }

    unsafe impl NSURLSessionDownloadDelegate for Follower {
        #[unsafe(method(URLSession:downloadTask:didFinishDownloadingToURL:))]
        fn finished(&self, _: &NSURLSession, task: &NSURLSessionDownloadTask, location: &NSURL) {
            // The file is gone when this returns.
            self.finish(match location.to_file_path() {
                _ if status(task) != 200 => Err(DownloadError::BadResponse(status(task))),
                Some(file) => move_file(&file, &self.ivars().target).map_err(|error| DownloadError::Failed(error.to_string())),
                None => Err(DownloadError::NoImage),
            });
        }

        #[unsafe(method(URLSession:downloadTask:didWriteData:totalBytesWritten:totalBytesExpectedToWrite:))]
        fn wrote(&self, _: &NSURLSession, task: &NSURLSessionDownloadTask, _: i64, written: i64, expected: i64) {
            let ivars = self.ivars();
            let problem = match status(task) {
                200 if written.max(expected) as u64 <= ivars.most => None,
                200 => Some(DownloadError::ChecksumMismatch),
                status => Some(DownloadError::BadResponse(status)),
            };
            if let Some(problem) = problem {
                self.finish(Err(problem));
                return task.cancel();
            }
            if expected <= 0 {
                return;
            }
            let part = (written as f64 / expected as f64).clamp(0.0, 1.0);
            let step = (part * 200.0) as u64;
            if ivars.told.swap(step, Ordering::Relaxed) != step {
                ivars.tell.try_send(Step::Loaded(part)).ok();
            }
        }
    }
);

impl Follower {
    fn finish(&self, result: Result<(), DownloadError>) {
        self.ivars().tell.try_send(Step::Done(result)).ok();
    }
}

fn status(task: &NSURLSessionTask) -> i64 {
    let response = task.response();
    let response = response.as_deref().and_then(|response| response.downcast_ref::<NSHTTPURLResponse>());
    response.map_or(0, |response| response.statusCode() as i64)
}

fn reason(error: &NSError) -> DownloadError {
    // SAFETY: a constant.
    let is_url = unsafe { &*error.domain() == NSURLErrorDomain };
    let no_way = [
        NSURLErrorNotConnectedToInternet,
        NSURLErrorNetworkConnectionLost,
        NSURLErrorTimedOut,
        NSURLErrorCannotFindHost,
        NSURLErrorCannotConnectToHost,
        NSURLErrorDNSLookupFailed,
    ];
    if is_url && no_way.contains(&error.code()) {
        DownloadError::NoConnection
    } else {
        DownloadError::Failed(error.localizedDescription().to_string())
    }
}

/// Loads an address into the file `target`, and stops when it gets longer than `most` bytes.
pub(crate) fn fetch(url: &str, target: PathBuf, most: u64, tell: Sender<Step>) {
    begin(url, None, target, most, tell);
}

/// A download that ends when this is dropped.
pub struct Fetching {
    steps: Receiver<Step>,
    task: Option<Retained<NSURLSessionDownloadTask>>,
}

impl Fetching {
    /// `fetch`, with nothing in the request that says more than it has to: no cookies, no language, no version of the app.
    pub fn new(url: &str, accept: &str, target: PathBuf, most: u64) -> Self {
        let (tell, steps) = async_channel::unbounded();
        Self { task: begin(url, Some(accept), target, most, tell), steps }
    }

    /// Ends with the file in its place, or without one.
    pub async fn follow(self, loaded: impl Fn(f64)) -> Result<(), DownloadError> {
        loop {
            match self.steps.recv().await {
                Ok(Step::Loaded(part)) => loaded(part),
                Ok(Step::Done(result)) => return result,
                Err(_) => return Err(DownloadError::NoConnection),
            }
        }
    }
}

impl Drop for Fetching {
    fn drop(&mut self) {
        if let Some(task) = &self.task {
            task.cancel();
        }
    }
}

fn begin(url: &str, quietly: Option<&str>, target: PathBuf, most: u64, tell: Sender<Step>) -> Option<Retained<NSURLSessionDownloadTask>> {
    // A click in a lab window once loaded 89 MB from Apple.
    if RealMac::claim().is_none() && !url.starts_with("http://127.0.0.1:") {
        tell.try_send(Step::Done(Err(DownloadError::Failed("Only Freshcoat itself downloads.".into())))).ok();
        return None;
    }
    let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) else {
        tell.try_send(Step::Done(Err(DownloadError::NoImage))).ok();
        return None;
    };
    let request = NSMutableURLRequest::requestWithURL(&url);
    if let Some(accept) = quietly {
        for (name, value) in [("Accept", accept), ("Accept-Language", "en"), ("User-Agent", "Freshcoat")] {
            request.setValue_forHTTPHeaderField(Some(&NSString::from_str(value)), &NSString::from_str(name));
        }
    }
    let follower = Follower::alloc().set_ivars(Ivars { target, most, tell, told: AtomicU64::new(0) });
    // SAFETY: NSObject's init has this signature.
    let follower: Retained<Follower> = unsafe { msg_send![super(follower), init] };
    // SAFETY: without a queue the session makes a serial one of its own.
    let session = unsafe {
        let configuration = if quietly.is_some() {
            NSURLSessionConfiguration::ephemeralSessionConfiguration()
        } else {
            NSURLSessionConfiguration::defaultSessionConfiguration()
        };
        NSURLSession::sessionWithConfiguration_delegate_delegateQueue(&configuration, Some(ProtocolObject::from_ref(&*follower)), None)
    };
    let task = session.downloadTaskWithRequest(&request);
    task.resume();
    // It lets go of the follower once the task is through.
    session.finishTasksAndInvalidate();
    Some(task)
}

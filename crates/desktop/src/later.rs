//! Futures that run on the main thread, polled from the main queue, which gpui's run loop drains too.

use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    future::Future,
    pin::Pin,
    rc::Rc,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context, Poll, Wake, Waker},
};

use dispatch2::DispatchQueue;

pub type Later<T> = Pin<Box<dyn Future<Output = T>>>;

/// An answer that is there already.
pub fn now<T: 'static>(value: T) -> Later<T> {
    Box::pin(std::future::ready(value))
}

/// Runs slow work on a thread of its own. None when it panicked. Dropping the answer doesn't stop the work.
pub fn offload<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Later<Option<T>> {
    let (send, receive) = async_channel::bounded(1);
    let started = std::thread::Builder::new().name("freshcoat-desktop".into()).spawn(move || {
        send.try_send(work()).ok();
    });
    Box::pin(async move {
        started.ok()?;
        receive.recv().await.ok()
    })
}

struct Task {
    /// Out while it is polled.
    future: RefCell<Option<Later<()>>>,
    signal: Arc<Signal>,
}

struct Signal {
    id: u64,
    queued: AtomicBool,
    woken: AtomicBool,
}

/// Rung whenever any task was woken, for `run_until`.
static BELL: (Mutex<u64>, Condvar) = (Mutex::new(0), Condvar::new());

impl Wake for Signal {
    fn wake(self: Arc<Self>) {
        self.woken.store(true, Ordering::Release);
        *BELL.0.lock().unwrap_or_else(|broken| broken.into_inner()) += 1;
        BELL.1.notify_all();
        if !self.queued.swap(true, Ordering::AcqRel) {
            DispatchQueue::main().exec_async(move || {
                self.queued.store(false, Ordering::Release);
                poll(self.id);
            });
        }
    }
}

thread_local! {
    static TASKS: RefCell<BTreeMap<u64, Rc<Task>>> = const { RefCell::new(BTreeMap::new()) };
    static NEXT: Cell<u64> = const { Cell::new(1) };
}

/// A running future. Dropping this ends it at the point where it waits.
pub(crate) struct Running(u64);

impl Drop for Running {
    fn drop(&mut self) {
        let ended = TASKS.try_with(|tasks| tasks.borrow_mut().remove(&self.0));
        // Its future can start or end others while it goes, so the list isn't borrowed any more.
        drop(ended);
    }
}

/// Starts it on the main queue's next turn, never in here.
pub(crate) fn spawn(future: Later<()>) -> Running {
    let id = NEXT.replace(NEXT.get() + 1);
    let signal = Arc::new(Signal { id, queued: AtomicBool::new(false), woken: AtomicBool::new(false) });
    let task = Rc::new(Task { future: RefCell::new(Some(future)), signal: signal.clone() });
    TASKS.with(|tasks| tasks.borrow_mut().insert(id, task));
    signal.wake();
    Running(id)
}

fn poll(id: u64) {
    let Some(task) = TASKS.with(|tasks| tasks.borrow().get(&id).cloned()) else { return };
    if !task.signal.woken.load(Ordering::Acquire) {
        return;
    }
    let Some(mut future) = task.future.borrow_mut().take() else { return };
    task.signal.woken.store(false, Ordering::Release);
    let waker = Waker::from(task.signal.clone());
    let done = future.as_mut().poll(&mut Context::from_waker(&waker)) == Poll::Ready(());
    if done {
        TASKS.with(|tasks| tasks.borrow_mut().remove(&id));
    } else if TASKS.with(|tasks| tasks.borrow().contains_key(&id)) {
        *task.future.borrow_mut() = Some(future);
        // Its turn can come from a run loop inside its own work, and then it was passed over.
        if task.signal.woken.load(Ordering::Acquire) {
            task.signal.clone().wake();
        }
    }
}

/// Runs this thread's tasks in turn until `done`. Blocks, so only for tests and the moment before quitting.
pub(crate) fn run_until(done: impl Fn() -> bool) {
    while !done() {
        let before = *BELL.0.lock().unwrap_or_else(|broken| broken.into_inner());
        for id in TASKS.with(|tasks| tasks.borrow().keys().copied().collect::<Vec<_>>()) {
            poll(id);
        }
        if done() {
            return;
        }
        let bell = BELL.0.lock().unwrap_or_else(|broken| broken.into_inner());
        if *bell == before {
            drop(BELL.1.wait_timeout(bell, std::time::Duration::from_secs(1)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_task_waits_for_another_thread_and_ends() {
        let heard = Rc::new(Cell::new(0));
        let tell = heard.clone();
        let _running = spawn(Box::pin(async move { tell.set(offload(|| 42).await.unwrap_or_default()) }));
        assert_eq!(heard.get(), 0);
        run_until(|| heard.get() == 42);
    }

    #[test]
    fn dropping_a_task_ends_it_where_it_waits() {
        let (steps, tell) = (Rc::new(Cell::new(0)), async_channel::bounded::<()>(1));
        let (seen, wait) = (steps.clone(), tell.1.clone());
        let running = spawn(Box::pin(async move {
            seen.set(1);
            wait.recv().await.ok();
            seen.set(2);
        }));
        run_until(|| steps.get() == 1);
        drop(running);
        tell.0.try_send(()).unwrap();
        let _other = spawn(Box::pin({
            let steps = steps.clone();
            async move { steps.set(steps.get() + 10) }
        }));
        run_until(|| steps.get() > 9);
        assert_eq!(steps.get(), 11);
    }

    #[test]
    fn work_that_panics_is_no_answer() {
        let answer = Rc::new(Cell::new(Some(1)));
        let tell = answer.clone();
        let _running = spawn(Box::pin(async move { tell.set(offload(|| -> i32 { std::panic::resume_unwind(Box::new(())) }).await) }));
        run_until(|| answer.get().is_none());
    }
}

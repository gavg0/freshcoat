use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use async_channel::{Receiver, Sender};
use freshcoat_kit::{PixelSize, Recipe};

use crate::{Cancel, Drawn, PictureCache, RenderError};

type Answer = Result<Drawn, RenderError>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    /// Nobody sees it yet: a page that may be opened next.
    Ahead,
    #[default]
    Visible,
    /// What the pointer is on.
    Now,
}

/// Draws thumbnails on its own threads. A few at once, the most urgent first, and among those what was asked for last: what
/// just came on screen is what you are looking at. Two askers of the same picture share one drawing.
pub struct PicturePool {
    inner: Arc<Inner>,
}

struct Inner {
    cache: Arc<PictureCache>,
    queue: Mutex<Queue>,
    to_read: Condvar,
    to_draw: Condvar,
}

#[derive(Default)]
struct Queue {
    jobs: HashMap<u64, Job>,
    /// The job a new asker of the same picture joins.
    open: HashMap<(String, bool), u64>,
    turn: u64,
    /// A large one is being drawn.
    has_large: bool,
    is_closed: bool,
}

struct Job {
    key: String,
    recipe: Recipe,
    size: PixelSize,
    keep: bool,
    stage: Stage,
    order: (Priority, u64),
    cancel: Cancel,
    askers: Vec<(u64, Sender<Answer>)>,
}

/// What a thread takes along, so the queue is free while it works.
struct Work {
    id: u64,
    key: String,
    recipe: Recipe,
    size: PixelSize,
    is_large: bool,
    keep: bool,
    cancel: Cancel,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// It may be on disk from the last time: quick, so it never waits behind a drawing.
    Read,
    Draw,
    Running,
}

impl Job {
    /// Larger than about 2560 × 1600. Drawing a whole display takes 250 to 500 MB for a moment, so only one is drawn at a time.
    fn is_large(&self) -> bool {
        self.stage == Stage::Draw && self.size.width as usize * self.size.height as usize > 4 << 20
    }
}

impl PicturePool {
    /// More at once only make each other slower.
    const DRAWERS: usize = 3;
    /// Enough for a fast scroll: a thumbnail takes about 10 ms.
    const READERS: usize = 4;

    pub fn new(cache: Arc<PictureCache>) -> Self {
        let inner = Arc::new(Inner { cache, queue: Mutex::default(), to_read: Condvar::new(), to_draw: Condvar::new() });
        for (stage, count) in [(Stage::Read, Self::READERS), (Stage::Draw, Self::DRAWERS)] {
            for _ in 0..count {
                let inner = inner.clone();
                let _ = std::thread::Builder::new().name("pictures".into()).spawn(move || inner.work(stage));
            }
        }
        Self { inner }
    }

    pub fn cache(&self) -> &Arc<PictureCache> {
        &self.inner.cache
    }

    /// Asks for a picture. It is there at once when it is in memory. Dropping the `Pending` takes the wish back. Pass `keep`
    /// false for pictures that are only looked at once.
    pub fn thumbnail(&self, recipe: &Recipe, size: PixelSize, keep: bool, priority: Priority) -> Pending {
        let (sender, answer) = async_channel::bounded(1);
        let key = PictureCache::key(recipe, size);
        if let Some(there) = self.inner.cache.known_key(&key) {
            let _ = sender.try_send(Ok(there));
            return Pending { answer, _wish: None };
        }
        let mut queue = self.inner.queue();
        queue.turn += 1;
        let turn = queue.turn;
        let name = (key.clone(), keep);
        let id = queue.open.get(&name).copied().unwrap_or(turn);
        let stage = if keep { Stage::Read } else { Stage::Draw };
        let job = queue.jobs.entry(id).or_insert_with(|| Job {
            key,
            recipe: recipe.clone(),
            size,
            keep,
            stage,
            order: (priority, turn),
            cancel: Cancel::new(),
            askers: Vec::new(),
        });
        job.askers.push((turn, sender));
        job.order = job.order.max((priority, turn));
        let stage = job.stage;
        queue.open.insert(name, id);
        drop(queue);
        self.inner.wake(stage);
        Pending { answer, _wish: Some(Wish { inner: self.inner.clone(), job: id, asker: turn }) }
    }
}

impl Drop for PicturePool {
    fn drop(&mut self) {
        let mut queue = self.inner.queue();
        queue.is_closed = true;
        queue.open.clear();
        for (_, job) in queue.jobs.drain() {
            job.cancel.cancel();
        }
        drop(queue);
        self.inner.to_read.notify_all();
        self.inner.to_draw.notify_all();
    }
}

impl Inner {
    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wake(&self, stage: Stage) {
        match stage {
            Stage::Read => self.to_read.notify_one(),
            Stage::Draw => self.to_draw.notify_one(),
            Stage::Running => {}
        }
    }

    fn work(&self, stage: Stage) {
        while let Some(Work { id, key, recipe, size, is_large, keep, cancel }) = self.next(stage) {
            let answer = match stage {
                Stage::Read => self.cache.stored(&key).map(Ok),
                // Two sizes of one key can't be: another job may have drawn it meanwhile, kept or not.
                _ => Some(match self.cache.known_key(&key) {
                    Some(there) => Ok(there),
                    // A thread that dies would leave `has_large` as it is, and no large one would ever be drawn again.
                    None => catch_unwind(AssertUnwindSafe(|| self.cache.draw(&key, &recipe, size, keep, &cancel)))
                        .unwrap_or_else(|_| Err(RenderError::failed("This picture couldn't be drawn."))),
                }),
            };
            let mut queue = self.queue();
            if is_large {
                queue.has_large = false;
                self.to_draw.notify_one();
            }
            let Some(answer) = answer else {
                if let Some(job) = queue.jobs.get_mut(&id) {
                    job.stage = Stage::Draw;
                    self.to_draw.notify_one();
                }
                continue;
            };
            if queue.open.get(&(key.clone(), keep)) == Some(&id) {
                queue.open.remove(&(key, keep));
            }
            let Some(job) = queue.jobs.remove(&id) else { continue };
            drop(queue);
            for (_, asker) in job.askers {
                let _ = asker.try_send(answer.clone());
            }
        }
    }

    fn next(&self, stage: Stage) -> Option<Work> {
        let bell = if stage == Stage::Read { &self.to_read } else { &self.to_draw };
        let mut queue = self.queue();
        loop {
            if queue.is_closed {
                return None;
            }
            let Queue { jobs, has_large, .. } = &mut *queue;
            let waiting = jobs.iter_mut().filter(|(_, job)| job.stage == stage && !(*has_large && job.is_large()));
            if let Some((id, job)) = waiting.max_by_key(|(_, job)| job.order) {
                let is_large = job.is_large();
                *has_large |= is_large;
                job.stage = Stage::Running;
                return Some(Work {
                    id: *id,
                    is_large,
                    key: job.key.clone(),
                    recipe: job.recipe.clone(),
                    size: job.size,
                    keep: job.keep,
                    cancel: job.cancel.clone(),
                });
            }
            queue = bell.wait(queue).unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn take_back(&self, id: u64, asker: u64) {
        let mut queue = self.queue();
        let Some(job) = queue.jobs.get_mut(&id) else { return };
        job.askers.retain(|(turn, _)| *turn != asker);
        if !job.askers.is_empty() {
            return;
        }
        job.cancel.cancel();
        let name = (job.key.clone(), job.keep);
        queue.jobs.remove(&id);
        if queue.open.get(&name) == Some(&id) {
            queue.open.remove(&name);
        }
    }
}

/// A picture on its way.
pub struct Pending {
    answer: Receiver<Answer>,
    _wish: Option<Wish>,
}

struct Wish {
    inner: Arc<Inner>,
    job: u64,
    asker: u64,
}

impl Pending {
    /// For gpui's executor or any other.
    pub async fn get(self) -> Answer {
        self.answer.recv().await.unwrap_or(Err(RenderError::Cancelled))
    }

    /// Blocks until it is there.
    pub fn wait(self) -> Answer {
        self.answer.recv_blocking().unwrap_or(Err(RenderError::Cancelled))
    }

    /// The picture if it is there already, once.
    pub fn ready(&self) -> Option<Answer> {
        self.answer.try_recv().ok()
    }
}

impl Drop for Wish {
    fn drop(&mut self) {
        self.inner.take_back(self.job, self.asker);
    }
}

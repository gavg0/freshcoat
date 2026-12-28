use std::collections::HashMap;
use std::sync::Mutex;

use freshcoat_kit::{Own, OwnFile};

use super::{Care, Kernel, source::source};
use crate::RenderError;
use crate::gpu::{Gpu, Movement, Pipeline, compiled, pipeline};
use crate::renderer::lock;

/// Another text has another one, and so has another limit.
type Key = (u64, u32, Movement);

/// What was made of the files.
#[derive(Default)]
pub struct OwnShaders(Mutex<HashMap<Key, Pipeline>>);

/// More than anybody has in use. Each takes some tens of kilobytes.
const MOST: usize = 120;

fn key(file: &OwnFile, movement: Movement) -> Key {
    (file.stamp, file.limit, movement)
}

impl OwnShaders {
    /// Whether nobody has to wait for it.
    pub fn has(&self, own: Own, movement: Movement) -> bool {
        own.file().is_some_and(|file| lock(&self.0).contains_key(&key(&file, movement)))
    }

    pub fn get(&self, gpu: &Gpu, own: Own, movement: Movement) -> Result<Kernel, RenderError> {
        let file = own.file().ok_or(RenderError::ShapeMissing(own))?;
        Ok(Kernel { pipeline: self.of(gpu, &file, movement)?, care: Some(Care::of(&file)) })
    }

    /// Compiles it if nobody has yet. A few milliseconds when this Mac has seen the text before, up to a tenth of a second when
    /// it hasn't.
    pub fn of(&self, gpu: &Gpu, file: &OwnFile, movement: Movement) -> Result<Pipeline, RenderError> {
        let key = key(file, movement);
        if let Some(there) = lock(&self.0).get(&key) {
            return Ok(there.clone());
        }
        let library = compiled(&gpu.device, &source(file, movement, false))?;
        let made = pipeline(&gpu.device, &library, "own_run")?;
        let mut all = lock(&self.0);
        if all.len() >= MOST {
            all.clear();
        }
        all.insert(key, made.clone());
        Ok(made)
    }
}

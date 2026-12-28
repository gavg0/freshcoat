//! Passes that go to the graphics chip together: for the film nobody can wait for each one.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::ptr::NonNull;

use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_foundation::NSRange;
use objc2_metal::{
    MTLBuffer, MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue, MTLComputeCommandEncoder, MTLDevice, MTLResourceOptions, MTLSize,
    MTLTexture,
};

use crate::RenderError;
use crate::gpu::{Gpu, Pipeline, Texture, failed};

pub struct Batch {
    open: RefCell<Open>,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    /// What those took that were sent ahead, in milliseconds.
    ahead: Cell<f32>,
}

struct Open {
    buffer: Retained<ProtocolObject<dyn MTLCommandBuffer>>,
    encoder: Retained<ProtocolObject<dyn MTLComputeCommandEncoder>>,
    is_open: bool,
}

/// Memory of ours a kernel writes into, so nothing has to be copied.
pub struct Paper {
    // Goes before the pixels: they have to be there for as long as Metal has a buffer over them.
    buffer: Retained<ProtocolObject<dyn MTLBuffer>>,
    pixels: Vec<u8>,
    is_ours: bool,
}

/// A page of Apple silicon.
const PAGE: usize = 16 * 1024;

impl Paper {
    pub fn new(gpu: &Gpu, bytes: usize) -> Result<Self, RenderError> {
        let none = || RenderError::failed("Not enough graphics memory.");
        let whole = bytes.next_multiple_of(PAGE);
        let mut pixels = vec![0_u8; whole];
        // `room` begins large ones on a page of their own.
        let is_ours = pixels.as_ptr().addr().is_multiple_of(PAGE);
        let buffer = if is_ours {
            let start = NonNull::new(pixels.as_mut_ptr().cast::<c_void>()).ok_or_else(none)?;
            let shared = MTLResourceOptions::StorageModeShared;
            // SAFETY: whole pages of ours. They go with this or after `filled` has waited.
            unsafe { gpu.device.newBufferWithBytesNoCopy_length_options_deallocator(start, whole, shared, None) }
        } else {
            gpu.device.newBufferWithLength_options(whole, MTLResourceOptions::StorageModeShared)
        };
        pixels.truncate(bytes);
        Ok(Self { buffer: buffer.ok_or_else(none)?, pixels, is_ours })
    }

    /// What is written so far, once that is done.
    pub fn copied(&self) -> Vec<u8> {
        if self.is_ours {
            return self.pixels.clone();
        }
        // SAFETY: the buffer is at least as long.
        unsafe { std::slice::from_raw_parts(self.buffer.contents().cast::<u8>().as_ptr(), self.pixels.len()) }.to_vec()
    }

    /// What `running` wrote, and how long it took.
    pub fn filled(mut self, running: Running) -> Result<(Vec<u8>, f32), RenderError> {
        let took = running.wait()?;
        if !self.is_ours {
            // SAFETY: the buffer is at least as long, and nobody writes to it any more.
            unsafe {
                self.buffer.contents().cast::<u8>().copy_to_nonoverlapping(NonNull::from(&mut self.pixels[..]).cast(), self.pixels.len())
            };
        }
        Ok((self.pixels, took))
    }
}

impl Batch {
    pub fn new(gpu: &Gpu) -> Result<Self, RenderError> {
        let queue = gpu.queue.clone();
        Ok(Self { open: RefCell::new(Open::new(&queue)?), queue, ahead: Cell::new(0.0) })
    }

    /// What is in it goes ahead, and the rest follows on its own. What `write_to` said has to be said again.
    pub fn send(&self) -> Result<Running, RenderError> {
        Ok(self.open.replace(Open::new(&self.queue)?).go(0.0))
    }

    /// Waits for one of those that went ahead, and counts its time in.
    pub fn waited(&self, sent: Running) -> Result<f32, RenderError> {
        let took = sent.wait()?;
        self.ahead.set(self.ahead.get() + took);
        Ok(took)
    }

    /// `T` is what the kernel calls its first buffer.
    pub fn run<T: Copy>(&self, pipeline: &Pipeline, textures: &[&Texture], parameters: &T, size: (usize, usize)) {
        let encoder = &self.open.borrow().encoder;
        encoder.setComputePipelineState(pipeline);
        let bound: Vec<*const ProtocolObject<dyn MTLTexture>> = textures.iter().map(|texture| &raw const *texture.0).collect();
        // SAFETY: the pointers are live textures, the command buffer keeps them, and the bytes are copied here.
        unsafe {
            encoder.setTextures_withRange(NonNull::from(&bound[..]).cast(), NSRange::new(0, textures.len()));
            encoder.setBytes_length_atIndex(NonNull::from(parameters).cast(), size_of::<T>(), 0);
        }
        encoder.dispatchThreads_threadsPerThreadgroup(
            MTLSize { width: size.0, height: size.1, depth: 1 },
            MTLSize { width: 16, height: 16, depth: 1 },
        );
    }

    pub fn write_to(&self, paper: &Paper) {
        // SAFETY: the kernel writes no further than the size it is told.
        unsafe { self.open.borrow().encoder.setBuffer_offset_atIndex(Some(&paper.buffer), 0, 1) };
    }

    pub fn go(self) -> Running {
        self.open.into_inner().go(self.ahead.get())
    }
}

impl Open {
    fn new(queue: &ProtocolObject<dyn MTLCommandQueue>) -> Result<Self, RenderError> {
        let none = || RenderError::failed("Metal has no command buffer.");
        let buffer = queue.commandBuffer().ok_or_else(none)?;
        let encoder = buffer.computeCommandEncoder().ok_or_else(none)?;
        Ok(Self { buffer, encoder, is_open: true })
    }

    fn go(mut self, ahead: f32) -> Running {
        self.close();
        self.buffer.commit();
        Running { buffer: self.buffer.clone(), ahead }
    }

    fn close(&mut self) {
        if std::mem::take(&mut self.is_open) {
            self.encoder.endEncoding();
        }
    }
}

/// Metal ends the program when an encoder goes that is still open.
impl Drop for Open {
    fn drop(&mut self) {
        self.close();
    }
}

/// On its way. Whoever drops it waits, because it may write into memory that goes next.
pub struct Running {
    buffer: Retained<ProtocolObject<dyn MTLCommandBuffer>>,
    ahead: f32,
}

impl Running {
    /// How long the chip took, in milliseconds.
    pub fn wait(self) -> Result<f32, RenderError> {
        self.buffer.waitUntilCompleted();
        match self.buffer.error() {
            Some(error) => Err(failed(&error)),
            None => Ok(self.ahead + ((self.buffer.GPUEndTime() - self.buffer.GPUStartTime()) * 1000.0) as f32),
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.buffer.waitUntilCompleted();
    }
}

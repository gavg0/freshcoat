//! The Metal side: device, kernels, textures, and running a pass in tiles.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::OnceLock;

use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_foundation::{NSRange, NSString};
use objc2_metal::{
    MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue, MTLCompileOptions, MTLComputeCommandEncoder, MTLComputePipelineState,
    MTLCreateSystemDefaultDevice, MTLDevice, MTLLibrary, MTLMathMode, MTLOrigin, MTLPixelFormat, MTLRegion, MTLSize, MTLStorageMode,
    MTLTexture, MTLTextureDescriptor, MTLTextureUsage,
};

use freshcoat_kit::{EffectKind, ShapeKind};

use crate::own::{Kernel, OwnShaders, Watch};
use crate::{Cancel, RenderError};

pub type Pipeline = Retained<ProtocolObject<dyn MTLComputePipelineState>>;

type Buffer = Retained<ProtocolObject<dyn MTLCommandBuffer>>;

/// Small tiles, one after the other, so a large picture never makes the screen stutter.
const TILE: usize = 640;

/// `P` in shader.metal.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Parameters {
    pub size: [f32; 2],
    pub offset: [f32; 2],
    pub a: [f32; 4],
    pub b: [f32; 4],
    pub kind: i32,
    pub seed: f32,
    pub phase: f32,
    pub pad: i32,
    /// The five colours, paper, ink and the two spot inks.
    pub pal: [[f32; 4]; 10],
}

/// Which version of a kernel draws. The stills keep one that never heard of movement: adding a zero is enough for Metal's fast
/// maths to round differently. The one that bends is its own for the same reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Movement {
    Still,
    Moving,
    /// Moving, with a hand under the picture.
    Bending,
}

#[derive(Clone)]
pub struct Texture(pub(crate) Retained<ProtocolObject<dyn MTLTexture>>);

// SAFETY: Metal's textures may be used from any thread; what is written is written before anybody else gets one.
unsafe impl Send for Texture {}
unsafe impl Sync for Texture {}

impl Texture {
    pub fn width(&self) -> usize {
        self.0.width()
    }

    pub fn height(&self) -> usize {
        self.0.height()
    }

    fn all(&self) -> MTLRegion {
        MTLRegion { origin: MTLOrigin { x: 0, y: 0, z: 0 }, size: MTLSize { width: self.width(), height: self.height(), depth: 1 } }
    }

    /// Copies its pixels out, rows without padding. `T` must be one pixel.
    pub fn read<T: Copy>(&self, out: &mut [T]) {
        assert!(out.len() >= self.width() * self.height());
        let Some(start) = NonNull::new(out.as_mut_ptr().cast::<c_void>()) else { return };
        // SAFETY: `out` holds every pixel.
        unsafe { self.0.getBytes_bytesPerRow_fromRegion_mipmapLevel(start, self.width() * size_of::<T>(), self.all(), 0) };
    }
}

pub struct Gpu {
    pub(crate) device: Retained<ProtocolObject<dyn MTLDevice>>,
    pub(crate) queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    still: Shapes,
    pub effect: Pipeline,
    pub finish: Pipeline,
    pub probe: Pipeline,
    movement: OnceLock<Retained<ProtocolObject<dyn MTLLibrary>>>,
    moving: OnceLock<Shapes>,
    coming: OnceLock<Pipeline>,
    bending: OnceLock<Shapes>,
    film: OnceLock<FilmKernels>,
    pub own: OwnShaders,
    pub watch: Watch,
}

/// What draws the included shapes.
pub struct Shapes {
    /// Most of them, and photos.
    base: Pipeline,
    pleats: Pipeline,
}

impl Shapes {
    fn new(device: &ProtocolObject<dyn MTLDevice>, library: &ProtocolObject<dyn MTLLibrary>) -> Result<Self, RenderError> {
        Ok(Self { base: pipeline(device, library, "base")?, pleats: pipeline(device, library, "pleats_alone")? })
    }

    fn of(&self, kind: ShapeKind) -> &Pipeline {
        if kind == ShapeKind::Pleats { &self.pleats } else { &self.base }
    }
}

/// What puts the frames of a `Composer` together.
pub struct FilmKernels {
    pub join: Pipeline,
    pub wipe: Pipeline,
    pub stamp: Pipeline,
    pub card: Pipeline,
}

// SAFETY: devices, queues and pipelines may be used from any thread.
unsafe impl Send for Gpu {}
unsafe impl Sync for Gpu {}

impl Gpu {
    pub fn new() -> Result<Self, RenderError> {
        let device = MTLCreateSystemDefaultDevice().ok_or(RenderError::NoGraphics)?;
        let queue = device.newCommandQueue().ok_or(RenderError::NoGraphics)?;
        let library = compiled(&device, include_str!("shader.metal"))?;
        let pipeline = |name| pipeline(&device, &library, name);
        let still = Shapes::new(&device, &library)?;
        let (effect, finish, probe) = (pipeline("fx")?, pipeline("finish")?, pipeline("probe")?);
        let (movement, moving, coming, bending, film) = Default::default();
        let (own, watch) = Default::default();
        Ok(Self { device, queue, still, effect, finish, probe, movement, moving, coming, bending, film, own, watch })
    }

    pub fn base(&self) -> &Pipeline {
        &self.still.base
    }

    pub fn shape(&self, kind: ShapeKind, movement: Movement) -> Result<Kernel, RenderError> {
        let included = match (kind, movement) {
            (ShapeKind::Own(own), _) => return self.own.get(self, own, movement),
            (_, Movement::Still) => &self.still,
            (_, Movement::Moving) => self.moving()?,
            (_, Movement::Bending) => self.bending()?,
        };
        Ok(included.of(kind).clone().into())
    }

    /// `comes`: the layer may be on its way, `b.w`.
    pub fn layer(&self, kind: EffectKind, comes: bool) -> Result<Kernel, RenderError> {
        let included = match kind {
            EffectKind::Own(own) => return self.own.get(self, own, if comes { Movement::Moving } else { Movement::Still }),
            _ if comes => self.coming()?,
            _ => &self.effect,
        };
        Ok(included.clone().into())
    }

    /// The shapes with what `M()` holds, made when the first picture moves.
    pub fn moving(&self) -> Result<&Shapes, RenderError> {
        kept(&self.moving, || Shapes::new(&self.device, self.movement()?))
    }

    /// `effect` for layers that come and go, `b.w`.
    pub fn coming(&self) -> Result<&Pipeline, RenderError> {
        kept(&self.coming, || pipeline(&self.device, self.movement()?, "fx"))
    }

    fn movement(&self) -> Result<&ProtocolObject<dyn MTLLibrary>, RenderError> {
        let source = concat!("#define MOVING\n#define HAND\n", include_str!("shader.metal"));
        kept(&self.movement, || compiled(&self.device, source)).map(|library| &**library)
    }

    /// `moving` with a hand under the picture, `pal[9]`.
    pub fn bending(&self) -> Result<&Shapes, RenderError> {
        kept(&self.bending, || {
            let source = concat!("#define MOVING\n#define HAND u=bent(u,q);\n", include_str!("shader.metal"));
            Shapes::new(&self.device, &*compiled(&self.device, source)?)
        })
    }

    /// Whether `bending` is there without waiting for it.
    pub fn can_bend(&self) -> bool {
        self.bending.get().is_some()
    }

    pub fn film(&self) -> Result<&FilmKernels, RenderError> {
        kept(&self.film, || {
            let library = compiled(&self.device, include_str!("film.metal"))?;
            let pipeline = |name| pipeline(&self.device, &library, name);
            Ok(FilmKernels { join: pipeline("join")?, wipe: pipeline("wipe")?, stamp: pipeline("stamp")?, card: pipeline("card")? })
        })
    }

    /// One the kernels write to. `shared` ones can be read here afterwards.
    pub fn texture(&self, width: usize, height: usize, format: MTLPixelFormat, shared: bool) -> Result<Texture, RenderError> {
        let usage = MTLTextureUsage::ShaderRead | MTLTextureUsage::ShaderWrite;
        self.make(width, height, format, usage, if shared { MTLStorageMode::Shared } else { MTLStorageMode::Private })
    }

    /// `pixels` are RGBA, premultiplied.
    pub fn upload(&self, pixels: &[u8], width: usize, height: usize) -> Result<Texture, RenderError> {
        self.uploaded(pixels, width, height, MTLPixelFormat::RGBA8Unorm)
    }

    pub fn uploaded(&self, pixels: &[u8], width: usize, height: usize, format: MTLPixelFormat) -> Result<Texture, RenderError> {
        assert!(pixels.len() >= width * height * 4);
        let texture = self.make(width, height, format, MTLTextureUsage::ShaderRead, MTLStorageMode::Shared)?;
        if let Some(start) = NonNull::new(pixels.as_ptr().cast_mut().cast::<c_void>()) {
            // SAFETY: `pixels` holds every row, and they are only read.
            unsafe { texture.0.replaceRegion_mipmapLevel_withBytes_bytesPerRow(texture.all(), 0, start, width * 4) };
        }
        Ok(texture)
    }

    fn make(
        &self,
        width: usize,
        height: usize,
        format: MTLPixelFormat,
        usage: MTLTextureUsage,
        storage: MTLStorageMode,
    ) -> Result<Texture, RenderError> {
        // SAFETY: a plain description; Metal says no to sizes it can't make.
        let descriptor =
            unsafe { MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(format, width, height, false) };
        descriptor.setUsage(usage);
        descriptor.setStorageMode(storage);
        self.device.newTextureWithDescriptor(&descriptor).map(Texture).ok_or_else(|| RenderError::failed("Not enough graphics memory."))
    }

    /// Runs a kernel for every pixel of `width` × `height` and waits for it.
    pub fn run(
        &self,
        kernel: &Kernel,
        textures: &[&Texture],
        parameters: Parameters,
        width: usize,
        height: usize,
        cancel: &Cancel,
    ) -> Result<(), RenderError> {
        let tile = kernel.care.map_or(TILE, |care| care.piece().isqrt().clamp(16, TILE));
        self.tiles(kernel, textures, parameters, width, height, tile, cancel)
    }

    /// The same in one piece.
    pub fn run_whole(
        &self,
        pipeline: &Pipeline,
        textures: &[&Texture],
        parameters: Parameters,
        width: usize,
        height: usize,
        cancel: &Cancel,
    ) -> Result<(), RenderError> {
        self.tiles(&pipeline.clone().into(), textures, parameters, width, height, width.max(height).max(1), cancel)
    }

    #[allow(clippy::too_many_arguments)]
    fn tiles(
        &self,
        kernel: &Kernel,
        textures: &[&Texture],
        mut parameters: Parameters,
        width: usize,
        height: usize,
        tile: usize,
        cancel: &Cancel,
    ) -> Result<(), RenderError> {
        let bound: Vec<*const ProtocolObject<dyn MTLTexture>> = textures.iter().map(|texture| &raw const *texture.0).collect();
        let bound = NonNull::from(&bound[..]).cast();
        // The next tile is ready while one is drawn: waiting for each took longer than drawing it when the Mac is busy.
        let mut drawn: Option<(Buffer, usize)> = None;
        let done = |(buffer, pixels): (Buffer, usize)| {
            buffer.waitUntilCompleted();
            buffer.error().map_or(Ok(()), |error| Err(failed(&error)))?;
            let took = || ((buffer.GPUEndTime() - buffer.GPUStartTime()) * 1000.0) as f32;
            kernel.care.map_or(Ok(()), |care| care.saw(self, pixels, took()))
        };
        for y in (0..height).step_by(tile) {
            for x in (0..width).step_by(tile) {
                cancel.check()?;
                parameters.offset = [x as f32, y as f32];
                let none = || RenderError::failed("Metal has no command buffer.");
                let buffer = self.queue.commandBuffer().ok_or_else(none)?;
                let encoder = buffer.computeCommandEncoder().ok_or_else(none)?;
                encoder.setComputePipelineState(&kernel.pipeline);
                // SAFETY: the pointers are live textures, and the bytes are what the kernels call `P`.
                unsafe {
                    encoder.setTextures_withRange(bound, NSRange::new(0, textures.len()));
                    encoder.setBytes_length_atIndex(NonNull::from(&parameters).cast(), size_of::<Parameters>(), 0);
                }
                let (wide, tall) = (tile.min(width - x), tile.min(height - y));
                encoder.dispatchThreads_threadsPerThreadgroup(
                    MTLSize { width: wide, height: tall, depth: 1 },
                    MTLSize { width: 16, height: 16, depth: 1 },
                );
                encoder.endEncoding();
                buffer.commit();
                drawn.replace((buffer, wide * tall)).map_or(Ok(()), done)?;
            }
        }
        drawn.map_or(Ok(()), done)
    }
}

/// Two threads may both make it; the first one's stays.
fn kept<T>(cell: &OnceLock<T>, make: impl FnOnce() -> Result<T, RenderError>) -> Result<&T, RenderError> {
    match cell.get() {
        Some(there) => Ok(there),
        None => make().map(|made| cell.get_or_init(|| made)),
    }
}

pub fn compiled(device: &ProtocolObject<dyn MTLDevice>, source: &str) -> Result<Retained<ProtocolObject<dyn MTLLibrary>>, RenderError> {
    let options = MTLCompileOptions::new();
    options.setMathMode(MTLMathMode::Fast);
    device.newLibraryWithSource_options_error(&NSString::from_str(source), Some(&options)).map_err(|e| failed(&e))
}

pub fn pipeline(
    device: &ProtocolObject<dyn MTLDevice>,
    library: &ProtocolObject<dyn MTLLibrary>,
    name: &str,
) -> Result<Pipeline, RenderError> {
    let function = library.newFunctionWithName(&NSString::from_str(name));
    let function = function.ok_or_else(|| RenderError::failed(format!("No shader named {name}.")))?;
    device.newComputePipelineStateWithFunction_error(&function).map_err(|e| failed(&e))
}

pub(crate) fn failed(error: &objc2_foundation::NSError) -> RenderError {
    RenderError::Failed(error.localizedDescription().to_string())
}

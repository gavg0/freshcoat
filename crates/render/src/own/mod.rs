//! Shapes and effects from files on the graphics chip. `source` writes the shader around one, `shaders` keeps what was made of
//! it, `trial` finds out whether it works, `elsewhere` does that in a process that can be stopped, `care` watches it from then on,
//! and `last` is for pictures whose file went away.

mod care;
mod elsewhere;
mod last;
mod shaders;
mod source;
mod trial;

pub use care::{Care, Kernel, Watch};
pub use elsewhere::{TRY, answer, tried_elsewhere, try_shape};
pub use freshcoat_kit::own::{last_name, unfinished};
pub use shaders::OwnShaders;
pub use trial::{Tried, tried};

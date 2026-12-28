//! What pages draw with: pictures, the frame around a page, notices.

mod crop;
mod frame;
mod images;
mod live_view;
mod notice;
mod out;
mod pace;
mod paint;
mod picture_view;
mod playing;
mod sheet;
mod turns;
mod wash;

pub use crop::{CropFrame, PhotoPeek, crop_frame, photo_part};
pub use frame::{PageFrame, page_frame, side};
pub use images::Images;
pub use live_view::{LiveShape, LiveView};
pub use notice::notices;
pub use out::{DraggedOut, Leaving};
pub use paint::{paint, paint_of, photo_colors};
pub use picture_view::{Detail, PictureView, drawn, framed, picture};
pub use sheet::image_of;
pub use wash::Wash;

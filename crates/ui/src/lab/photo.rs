use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

use gpui::{App, Window};
use image::RgbaImage;

use super::{folder, lights};

/// Writes the window's own frames to `$FRESHCOAT_LAB/shots` whenever `$FRESHCOAT_LAB/photos` gets a new line `name count gap`. A
/// file of its own, so a drag that is under way can be photographed.
pub(super) fn photograph(window: &mut Window, cx: &mut App) {
    let Some(folder) = folder() else { return };
    window
        .spawn(cx, async move |cx| {
            let mut read = 0;
            loop {
                cx.background_executor().timer(Duration::from_millis(20)).await;
                let text = fs::read_to_string(folder.join("photos")).unwrap_or_default();
                let lines: Vec<&str> = text.split_inclusive('\n').filter(|line| line.ends_with('\n')).collect();
                for line in lines.iter().skip(read) {
                    let mut words = line.split_whitespace();
                    let name = words.next().unwrap_or("shot").to_owned();
                    let count: usize = words.next().and_then(|word| word.parse().ok()).unwrap_or(1);
                    let gap = Duration::from_secs_f32(words.next().and_then(|word| word.parse().ok()).unwrap_or(0.1));
                    let mut writes = Vec::new();
                    for i in 0..count {
                        let began = Instant::now();
                        let photo =
                            cx.update(|window, _| (window.render_to_image(), lights::places(window), f64::from(window.scale_factor())));
                        let Ok((frame, buttons, scale)) = photo else { return };
                        let file = if count == 1 { format!("{name}.png") } else { format!("{name}-{i:02}.png") };
                        let path = folder.join("shots").join(file);
                        match frame {
                            Ok(mut frame) => writes.push(cx.background_executor().spawn(async move {
                                lights::draw(&mut frame, &buttons, scale);
                                write(&frame, &path)
                            })),
                            Err(error) => eprintln!("lab: no photo: {error:#}"),
                        }
                        if i + 1 < count {
                            cx.background_executor().timer(gap.saturating_sub(began.elapsed())).await;
                        }
                    }
                    for write in writes {
                        if let Err(error) = write.await {
                            eprintln!("lab: no photo: {error}");
                        }
                    }
                }
                read = lines.len();
            }
        })
        .detach();
}

/// Under its name only once it is whole.
fn write(frame: &RgbaImage, path: &Path) -> image::ImageResult<()> {
    let half = path.with_extension("half");
    frame.save_with_format(&half, image::ImageFormat::Png)?;
    Ok(fs::rename(half, path)?)
}

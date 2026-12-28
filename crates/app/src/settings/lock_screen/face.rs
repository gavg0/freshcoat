//! A lock screen in small: date, clock and the way in, over the picture.

use freshcoat_model::LiveView;
use freshcoat_ui::{Icon, fg, ground, icon, motion::lerp, picture_edge, poster, sans};
use gpui::{Div, Entity, FontWeight, ParentElement, Styled, div, linear_color_stop, linear_gradient, px};
use jiff::ZonedDateTime;

/// Shares of the height, as macOS 26 sets them.
const DATE: (f32, f32) = (0.076, 0.043);
const CLOCK: (f32, f32) = (0.156, 0.205);
const WIDTH: f32 = 104.0;
const DOOR: (f32, f32) = (0.085, 0.085);

/// `bright` says how bright the picture is, 0 to 1: that much more it needs behind the words.
pub fn face(live: &Entity<LiveView>, (wide, high): (f32, f32), radius: f32, now: ZonedDateTime, bright: f32) -> Div {
    let shade = lerp(0.28, 0.48, bright);
    let veil = linear_gradient(180.0, linear_color_stop(ground().opacity(shade), 0.0), linear_color_stop(ground().opacity(0.0), 0.62));
    let line = |top: f32| div().absolute().left_0().w_full().top(px((high * top).round())).flex().justify_center();
    let door = (high * DOOR.1).round().max(20.0);
    div()
        .relative()
        .flex_none()
        .w(px(wide))
        .h(px(high))
        .child(live.clone())
        .child(div().absolute().inset_0().rounded(px(radius)).bg(veil))
        .child(line(DATE.0).child(
            sans((high * DATE.1).max(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(fg()).child(now.strftime("%A %-d %B").to_string()),
        ))
        .child(line(CLOCK.0).child(poster(now.strftime("%H:%M").to_string(), high * CLOCK.1, WIDTH).color(fg())))
        .child(
            div().absolute().left(px(((wide - door) / 2.0).round())).bottom(px((high * DOOR.0).round())).child(
                div()
                    .size(px(door))
                    .rounded(px(door / 2.0))
                    .bg(ground().opacity(0.5))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(Icon::Lock, (door * 0.46).round()).text_color(fg())),
            ),
        )
        .child(picture_edge(radius, 0.0))
}

//! "New collection": pick a style, get new pictures in it, click the good ones.
//!
//! A style is anything with a look (`freshcoat_kit::Style`): one of Freshcoat's own, a collection, a picture, a mix of one's own.
//! Each is a strip of the paint card on top; the pictures in it hang on the wall below, one round under the other.

mod band;
mod desk;
mod driven;
mod fly;
mod keeping;
mod look;
mod opening;
mod page;
mod picks;
mod roll;
mod sizes;
mod strips;
mod takes;
mod tiles;
mod tools;
mod tray;
mod view;
mod words;
mod yours;

pub use page::StylesPage;

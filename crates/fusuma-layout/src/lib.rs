//! Fusuma layout: integer box layout for user interfaces.
//!
//! Whole pixels only, no allocation and no floating point, so the same tree lays out the same on a chip without an FPU and on
//! a desktop. The crate holds the geometry ([`Rect`], [`Size`], [`Point`]) and the words a layout is described in ([`Axis`],
//! [`Length`], [`CrossAlign`], [`Justify`], [`SelfAlign`]); rows and columns follow CSS flexbox and are checked against
//! [Taffy](https://github.com/DioxusLabs/taffy) in the tests of `fusuma-ui`.
#![no_std]

pub mod flex;
pub mod geometry;
mod style;

pub use flex::{Each, Item, Plan};
pub use geometry::{Point, Rect, Size};
pub use style::{Axis, CrossAlign, Intrinsic, Justify, Length, Pin, SelfAlign, Track, TrackSize};

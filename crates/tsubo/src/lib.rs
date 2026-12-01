//! `tsubo`: integer box layout for user interfaces (the layout engine of Fusuma).
//!
//! A tsubo is a Japanese floor measure, a whole unit of two tatami mats: here every size is a whole pixel.
//!
//! Whole pixels only, no allocation and no floating point, so the same tree lays out the same on a chip without an FPU and on
//! a desktop. The crate holds the geometry ([`Rect`], [`Size`], [`Point`]) and the words a layout is described in ([`Axis`],
//! [`Length`], [`CrossAlign`], [`Justify`], [`SelfAlign`]); rows and columns follow CSS flexbox and are checked against
//! [Taffy](https://github.com/DioxusLabs/taffy) in the tests of `fusuma-ui`.
//!
//! What it does not hold: the walk over a tree of nodes, which lives in `fusuma-ui`. A child is only an [`Item`] here.
#![no_std]

pub mod flex;
pub mod geometry;
mod style;

pub use flex::{Child, Cross, Each, Item, Line, Placed, Plan, Run, Stick, Sums};
pub use geometry::{Point, Rect, Size};
pub use style::{Axis, CrossAlign, Intrinsic, Justify, Length, Pin, SelfAlign, Track, TrackSize};

/// Compiles the example in the README, so it cannot go stale.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExample;

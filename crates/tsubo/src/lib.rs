//! `tsubo`: integer box layout for user interfaces (the layout engine of Fusuma).
//!
//! A tsubo is a Japanese floor measure, a whole unit of two tatami mats: here every size is a whole pixel.
//!
//! Whole pixels only, no allocation and no floating point, so the same tree lays out the same on a chip without an FPU and on
//! a desktop. Three layers, each usable without the one above:
//!
//! - the geometry ([`Rect`], [`Size`], [`Point`]) and the words a layout is described in ([`Axis`], [`Length`],
//!   [`CrossAlign`], [`Justify`], [`SelfAlign`]);
//! - the flex solver over plain values: [`Plan`] settles the room between [`Item`]s, and a [`Line`] gives every [`Child`] of a
//!   row or column its place (grow, shrink, bounds, margins and auto margins, alignment, baselines, sticky children);
//! - [`wrap`]: rows that wrap and grids (tracks, children over columns and rows, rows of a fixed or shared height) over any
//!   list of children, handed out one by one with their place;
//! - [`tree`]: rows, columns, wrapping rows and grids over any tree that implements [`tree::Nodes`], measured and placed in
//!   two walks.
//!
//! Rows and columns follow CSS flexbox and are checked against [Taffy](https://github.com/DioxusLabs/taffy), here
//! (`tests/taffy_oracle.rs`, `tests/wrap_oracle.rs`) and in the tests of `fusuma-ui`, whose own tree walk (scrolling, pins,
//! only what changed) is built on the same solver and the same walk over lines.
#![no_std]

pub mod flex;
pub mod geometry;
mod style;
pub mod tree;
pub mod wrap;

pub use flex::{Child, Cross, Each, Item, Line, Placed, Plan, Run, Stick, Sums};
pub use geometry::{Point, Rect, Size};
pub use style::{Axis, CrossAlign, Intrinsic, Justify, Length, Pin, SelfAlign, Track, TrackSize};

/// Compiles the example in the README, so it cannot go stale.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExample;

#![doc = include_str!("../README.md")]
#![no_std]

#[cfg(feature = "alloc")]
extern crate alloc;

#[cfg(feature = "png")]
extern crate std;

mod cpu;
pub mod raster;
#[cfg(feature = "alloc")]
mod window;

pub use cpu::*;
#[cfg(feature = "png")]
pub use window::{EncodeError, png};
#[cfg(feature = "alloc")]
pub use window::{Rgba, new, rgba8};

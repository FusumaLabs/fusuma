#![doc = include_str!("../README.md")]
#![no_std]

#[cfg(feature = "alloc")]
extern crate alloc;

#[cfg(any(feature = "png", feature = "gpu"))]
extern crate std;

#[cfg(feature = "gpu")]
mod auto;
mod cpu;
#[cfg(feature = "gpu")]
pub mod gpu;
pub mod raster;
#[cfg(feature = "alloc")]
mod window;

#[cfg(feature = "gpu")]
pub use auto::Sumie;
pub use cpu::*;
#[cfg(feature = "png")]
pub use window::{EncodeError, png};
#[cfg(feature = "alloc")]
pub use window::{Rgba, new, rgba8};

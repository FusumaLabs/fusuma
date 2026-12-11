#![doc = include_str!("../README.md")]
#![no_std]

#[cfg(feature = "alloc")]
extern crate alloc;

mod cpu;
pub mod raster;

pub use cpu::*;

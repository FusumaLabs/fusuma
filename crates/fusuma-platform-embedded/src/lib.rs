#![doc = include_str!("../README.md")]
#![no_std]

extern crate alloc;

mod board;
mod driver;
pub mod eink;
mod surface;
mod target;

pub use board::{
    Block, Board, ByteOrder, HELD_THROUGH_ERRORS, HeldTouch, Pixels, aligned, band_rows, orient,
    rgb565,
};
pub use driver::{Driver, DriverError, Step, Timing};
pub use surface::{DrawError, LINKED, Surface};
pub use target::{Arch, Chip, computer_simd, esp_hardware, hardware, has_fpu, has_simd};

#![doc = include_str!("../README.md")]

pub mod geom;
pub mod json;
pub mod lottie;
pub mod svg;

pub use geom::{Affine, Seg};
pub use lottie::Lottie;
pub use svg::Svg;

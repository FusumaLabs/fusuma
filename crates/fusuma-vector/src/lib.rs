#![doc = include_str!("../README.md")]

pub mod geom;
pub mod json;
pub mod lottie;
pub mod paths;
pub mod svg;

pub use geom::{Affine, Seg};
pub use lottie::Lottie;
pub use paths::{OnRenderer, Paths};
pub use svg::Svg;

//! Fusuma render: a small renderer abstraction for 2D user interfaces.
//!
//! A toolkit draws through the [`Renderer`] trait: filled and stroked rectangles, circles and
//! paths, text, images, a clip and a translation. Backends implement it for different targets:
//! an integer, `no_std` one for microcontroller displays (`sumie`), an
//! anti-aliased one on RGBA8 for desktops, phones and the web (`sumie`), and later a GPU one.
//! The crate is `no_std`, needs no allocator and knows nothing about any operating system.
//!
//! With the `conformance` feature, [`conformance::run_all`] is the test-suite a backend runs to
//! show that it draws the same scene as the others.
#![no_std]

#[cfg(feature = "bitmap")]
pub mod bitmap;
pub mod color;
pub mod corners;
pub mod dash;
pub mod effects;
pub use tsubo::geometry;
pub mod image;
pub mod measure;
pub mod path;
pub mod renderer;
pub mod shader;
pub mod shader_text;
pub mod shape;
pub mod stroke;
pub mod text;

#[cfg(feature = "conformance")]
pub mod conformance;

pub use color::Color;
pub use corners::{CornerKind, CornerSet, CornerStyle, Corners, Outline};
pub use dash::Dash;
pub use effects::{
    BLUR_REACH, BlendMode, Compose, Direction, Filter, Gradient, MAX_STOPS, Shadow, blur_passes,
};
pub use geometry::{Point, Rect, Size};
pub use image::{Along, Anchor, Extend, Fit, Image, Sampling, shown_at, source_of};
pub use measure::Measure;
pub use path::{PathCmd, as_rect, triangle};
pub use renderer::{Capabilities, Error, MIN_STATE_DEPTH, Probe, Renderer};
pub use shader::{Kernel, PARAMS, Shader, ShaderCx, Uniforms, Wgsl};
pub use shader_text::{ParseError, TextShader};
pub use shape::{Affine, Border, Paint, Shape};
pub use stroke::{StrokeCap, StrokeJoin, StrokeStyle};
pub use text::{
    Align, Font, TextInkBounds, TextInkMetrics, TextStyle, default_text_line_height, left_edge,
};

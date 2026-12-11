#![doc = include_str!("../README.md")]
#![cfg_attr(not(feature = "std"), no_std)]

#[cfg(feature = "alloc")]
extern crate alloc;

// The toolkit at the top level: `fusuma::Tree`, `fusuma::Button...`.
pub use fusuma_ui::*;

/// The drawing layer: the `Renderer` trait, geometry, colour, text and images.
pub use fusuma_render as render;

/// The text-cell output: a cell grid, a diff of two frames, an ANSI encoder and a key decoder, for a terminal, a
/// serial console or a character panel.
pub use fusuma_cells as cells;

mod reactive;

#[cfg(feature = "alloc")]
#[doc(hidden)]
pub mod doc;

// The Elm architecture at the top level: `fusuma::Program`, `fusuma::button`, `fusuma::column`. An explicit export wins over
// the glob of the toolkit below it, so a name both have (`Stepper`) is the Elm view here and the widget under `fusuma::ui`.
pub use reactive::*;
// A name both layers have: here it is the Elm view; the toolkit's widget is `fusuma::ui::Stepper`.
pub use reactive::Stepper;

/// The toolkit under the Elm layer (the retained tree, layout, widgets, themes), for what the views do not cover.
pub use fusuma_ui as ui;

/// Animation: easing, tweens, keyframes, springs and decay.
pub use fusuma_anim as anim;

/// The renderer choice: which backend a machine draws with, from its hardware, with overrides.
pub use fusuma_platform as platform;

/// Vector text: Parley layout over the bundled fonts (the `text` feature and a `font-*` one).
#[cfg(feature = "text")]
pub use fusuma_text as text;

/// The font families and presets the build linked, and the `FontSet` that picks among them (the `fonts` feature).
#[cfg(feature = "fonts")]
pub use fusuma_fonts as fonts;

/// Every Lucide icon as a typed [`Icon`], and what draws them: the font, SVG, and shapes. The font and
/// the shapes are linked by the `icons` feature.
pub use fusuma_icons as icons;
pub use fusuma_icons::Icon;

/// Avatars from any seed (the `avatars` feature; also the crate `fusuma-avatars`, which needs nothing else).
#[cfg(feature = "avatars")]
pub use fusuma_avatars as avatars;

/// SVG and Lottie pictures (the `vector` feature; also the crate `fusuma-vector`).
#[cfg(feature = "vector")]
pub use fusuma_vector as vector;

/// Charts (the `charts` feature; also the crate `fusuma-charts`): `fusuma::charts::ChartBox` is a widget, so a view has
/// `widget(&CHART, Show::of(0))`.
#[cfg(feature = "charts")]
pub use fusuma_charts as charts;

#[cfg(feature = "vector")]
mod vector_box;
#[cfg(feature = "vector")]
pub use vector_box::{LottieBox, Play, SvgBox};

/// The renderer backends linked by the `renderer-*` features.
pub mod renderers {
    /// The integer, `no_std` renderer for microcontroller displays (`renderer-integer`).
    #[cfg(feature = "renderer-integer")]
    pub use fusuma_render_integer as embedded;
    /// Vello on a GPU (`renderer-vello-gpu`).
    #[cfg(feature = "renderer-vello-gpu")]
    pub use fusuma_render_vello as vello_gpu;
    /// Vello on the CPU (`renderer-vello-cpu`).
    #[cfg(feature = "renderer-vello-cpu")]
    pub use fusuma_render_vello_cpu as vello_cpu;
    /// Fusuma's own renderer (`renderer-sumie`).
    #[cfg(feature = "renderer-sumie")]
    pub use sumie;
}

//! The web host: a `fusuma` [`App`](fusuma::App) in a page.
//!
//! One `<canvas>` and nothing else the page has to provide: [`start`] takes the canvas, draws the app with sumie (with the
//! feature `gpu`, its GPU engine on the browser's WebGPU when it has it; else on the CPU into WebAssembly memory, a changed
//! rectangle at a time), and feeds it the
//! page's pointer, touch, wheel, keys, clipboard and input method (a hidden `<textarea>` follows the focused field and takes
//! typing and a phone's keyboard). A hidden copy of the widgets with ARIA is kept for a screen reader.
//!
//! The address can ask for a look: `?renderer=cpu` (the CPU even with WebGPU), `?dpr=0.7` (fewer pixels), `?embed=1` (the page around keeps the
//! wheel, the finger and the keys until a press inside) and `?stats=1` (`data-frames`, `data-draw-ms` on the canvas); an app
//! reads its own through [`Page::param`].
//!
//! The host is a **page-lifetime singleton**: one call to [`start`] is accepted per window, even across WebAssembly instances. It installs
//! permanent listeners and helper DOM; there is no unmount or remount. A second call returns an error before side
//! effects, including while the first starts. If startup fails, reload the page before trying again.
//!
//! ```ignore
//! #[wasm_bindgen(start)]
//! pub fn start() { fusuma_platform_web::start(Config::new(include_str!("../fusuma.toml")), |page| MyApp::new(page.width, page.height)); }
//! ```
//!
//! The crate is WebAssembly only: on any other target it is empty, so a workspace builds everywhere.

#[cfg(target_arch = "wasm32")]
mod deadline;
#[cfg(all(target_arch = "wasm32", feature = "gpu"))]
mod gpu;
#[cfg(any(test, target_arch = "wasm32"))]
mod lifecycle;
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
pub use web::{Config, Page, local_get, local_set, start};

pub mod calc;

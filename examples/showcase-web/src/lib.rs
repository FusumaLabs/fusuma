//! The Fusuma components showcase in a web page: `fusuma-gallery` (or with `--features program` the `Program` example) on
//! the web host, [`fusuma_platform_web`]. All this adds is the look the address can ask for and the theme mode kept between
//! visits.

// The crate is WebAssembly only: on any other target it is empty, so the workspace builds everywhere.
#![cfg(target_arch = "wasm32")]

use fusuma_platform_web::{Config, Page, local_get, local_set};
use wasm_bindgen::prelude::*;

/// The settings of this build: fonts and palette, as for every other host.
const SETTINGS: &str = include_str!("../fusuma.toml");

/// The key the mode is kept under in `localStorage`.
#[cfg(not(feature = "program"))]
const MODE_KEY: &str = "fusuma.mode";

/// Builds the page's app and starts the loop.
///
/// # Errors
/// A JavaScript error when the page has no canvas.
#[cfg(not(feature = "program"))]
#[wasm_bindgen(start)]
pub fn start() -> Result<(), JsValue> {
    use fusuma_gallery::{Mode, Showcase};
    // The mode kept from the last visit, unless the address asks for a look (a screenshot) or this is a frame.
    let mut kept = "";
    let config = Config::<Showcase>::new(SETTINGS)
        .bar("site")
        .on_frame(move |app| {
            let now = app.mode().key();
            if now != kept {
                kept = now;
                local_set(MODE_KEY, now);
            }
        });
    let config = config.on_start(|app, page| {
        // The address can ask for a look, so a screenshot test takes the same picture every time: `?page=Navigation&dark=0
        // &palette=ember&still=1&menu=1`. It runs after the host has given the app its palette, so it is not undone.
        let param = Page::param;
        app.set_start(
            param("page").as_deref(),
            param("dark").map(|v| v != "0"),
            param("palette").as_deref(),
            param("still").is_some(),
            param("menu").is_some(),
        );
        if !page.embed
            && param("dark").is_none()
            && let Some(mode) = local_get(MODE_KEY).and_then(|w| Mode::from_key(&w))
        {
            app.set_start_mode(mode);
        }
        if page.embed {
            app.set_embed(true);
        }
    });
    fusuma_platform_web::start(config, |page: &Page| Showcase::new(page.width, page.height))
}

/// Builds the page's app and starts the loop.
///
/// # Errors
/// A JavaScript error when the page has no canvas.
#[cfg(feature = "program")]
#[wasm_bindgen(start)]
pub fn start() -> Result<(), JsValue> {
    // The hand-driven showcase is not run, but stays a dependency so the page builds either way.
    use fusuma_gallery as _;
    let _ = (local_get, local_set);
    fusuma_platform_web::start(
        Config::<fusuma_showcase::App>::new(SETTINGS).bar("site"),
        |page: &Page| fusuma_showcase::App::new(page.width, page.height),
    )
}

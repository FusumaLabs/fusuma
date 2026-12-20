# fusuma-platform-web

Fusuma in a web page. One `<canvas>`; sumie draws on the CPU or, with `gpu`, on WebGPU, falling back to the CPU.
Pointer, touch, wheel, keys, the clipboard and an input method (a hidden `<textarea>` follows the focused field) come from the
page. A hidden copy of the widgets with ARIA goes to a screen reader (via `fusuma-access`).

```toml
[dependencies]
fusuma = { version = "0.3", features = ["fonts-fusuma"] }
fusuma-platform-web = "0.3"
wasm-bindgen = "0.2"
```

No features are on by default. `gpu` enables WebGPU; without it the CPU picture is copied to the canvas a changed
rectangle at a time.

```rust,ignore
use fusuma_platform_web::{Config, Page};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(start)]
pub fn start() -> Result<(), JsValue> {
    fusuma_platform_web::start(Config::new(include_str!("../fusuma.toml")), |page: &Page| {
        MyApp::new(page.width, page.height) // any `fusuma::App`
    })
}
```

The page needs `<canvas id="fusuma" tabindex="0">`. Build with `wasm-bindgen --target web` (see `scripts/web.nu` in the repository).

The address can ask for a look: `?renderer=cpu|gpu`, `?dpr=0.7` (fewer pixels), `?embed=1` (the page around keeps the wheel,
finger and keys until a press inside; the app's `App::scrolls_at` says where it has something to scroll), `?stats=1`. An app
reads its own with `Page::param`, and keeps things between visits with `local_get` / `local_set`.

WebAssembly only: on any other target the crate is empty except `calc` (pixel ratio, canvas size, touch mapping), which is
plain arithmetic and tested natively. Screen-reader support has not been tried with a real reader yet.

## Lifetime

The host owns the page for the lifetime of its window, even across WebAssembly instances. It reserves the window property
`__fusuma_web_host_started__`, installs permanent event listeners and helper DOM, and supports one app only: a second `start` returns an error synchronously before side effects, even while the first
is starting. There is no unmount or remount. Startup errors after that are reported asynchronously in the console and
page; reload to retry. A failed animation-frame or deadline-timer registration is logged once for that request; the
callback is retired without a wake and a later independent wake may retry. A successfully registered deadline still fires
once even if an unrelated frame happens first; deadline timers are not canceled or coalesced. After GPU fallback, events
from a retained reference to the old canvas are ignored.

## Start-up choices

The web host sends Compact density at startup. Set `[theme] density = "comfortable"` in `fusuma.toml` for larger
touch controls; touch events do not change this choice.

`Config::on_start(|app, page| ..)` runs once, after the host has given the app the palette of its settings, the screen and
the size. Choose a palette or a page from the address there: in the function that builds the app, the host's palette
would be put over it.

## Licence

MIT.

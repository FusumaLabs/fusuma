//! Browser-only test fixture. It compiles the host's actual private deadline seam, not a copy.

#[path = "../../../src/deadline.rs"]
mod deadline;
#[path = "../../../src/lifecycle.rs"]
#[allow(dead_code)]
mod lifecycle;

use std::cell::{Cell, RefCell};
use wasm_bindgen::{JsValue, prelude::wasm_bindgen};

thread_local! {
    static DROPS: Cell<u32> = const { Cell::new(0) };
    static WAKES: Cell<u32> = const { Cell::new(0) };
    static ATTEMPTS: Cell<u32> = const { Cell::new(0) };
    static REGISTERED: RefCell<Option<js_sys::Function>> = const { RefCell::new(None) };
}

struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        DROPS.with(|drops| drops.set(drops.get() + 1));
    }
}

fn wake() -> impl FnOnce() {
    let guard = Guard;
    move || {
        let _owned = guard;
        WAKES.with(|wakes| wakes.set(wakes.get() + 1));
    }
}

/// The first registrar refuses the callback; a later independent wake uses the actual browser timer.
#[wasm_bindgen]
pub fn regression_start() -> Result<(), JsValue> {
    let failed = deadline::register(wake(), |_| {
        ATTEMPTS.with(|attempts| attempts.set(attempts.get() + 1));
        Err(JsValue::from_str("injected timeout registration failure"))
    });
    if failed.err().and_then(|e| e.as_string()).as_deref()
        != Some("injected timeout registration failure")
        || snapshot() != "1,0,1"
    {
        return Err(JsValue::from_str(
            "failed registration leaked, woke, retried or hid its error",
        ));
    }
    deadline::register(wake(), |callback| {
        ATTEMPTS.with(|attempts| attempts.set(attempts.get() + 1));
        REGISTERED.with(|saved| *saved.borrow_mut() = Some(callback.clone()));
        web_sys::window()
            .ok_or_else(|| JsValue::from_str("window is absent"))?
            .set_timeout_with_callback_and_timeout_and_arguments_0(callback, 0)
            .map(|_| ())
    })?;
    if snapshot() != "1,0,2" {
        return Err(JsValue::from_str(
            "registered timer retired or woke before firing",
        ));
    }
    Ok(())
}

/// drops,wakes,registration attempts. Read after the browser event loop runs the timer.
#[wasm_bindgen]
pub fn snapshot() -> String {
    format!(
        "{},{},{}",
        DROPS.with(Cell::get),
        WAKES.with(Cell::get),
        ATTEMPTS.with(Cell::get)
    )
}

/// A once callback is retired after its first call and must reject a second invocation.
#[wasm_bindgen]
pub fn regression_retired_callback_rejects_reuse() -> bool {
    REGISTERED.with(|saved| {
        saved
            .borrow_mut()
            .take()
            .is_some_and(|callback| callback.call0(&JsValue::UNDEFINED).is_err())
    })
}

//! Browser-owned one-shot deadline callbacks.

use wasm_bindgen::{JsCast, JsValue, closure::Closure};

/// The registrar retains the function on success. On failure it must not retain or invoke it.
/// `wake` is retired without being called on failure, and called at most once on success.
pub(crate) fn register(
    wake: impl FnOnce() + 'static,
    registrar: impl FnOnce(&js_sys::Function) -> Result<(), JsValue>,
) -> Result<(), JsValue> {
    crate::lifecycle::register_deadline(
        |cancelled| {
            Closure::once_into_js(move || {
                if !cancelled.get() {
                    wake();
                }
            })
        },
        |callback| registrar(callback.unchecked_ref()),
        |callback| {
            // `once_into_js` drops its closure only when called, including a rejected registration.
            let _ = callback
                .unchecked_ref::<js_sys::Function>()
                .call0(&JsValue::UNDEFINED);
        },
    )
}

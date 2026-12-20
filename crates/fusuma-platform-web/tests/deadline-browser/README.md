# Deadline callback browser regression

This standalone, unpublished fixture compiles the **actual private** `src/deadline.rs` and `src/lifecycle.rs` modules by path. It uses no test feature or introspection API in the shipped crate. Its first registrar returns a deterministic injected error; the second uses the browser's real `window.setTimeout`. The failure must propagate, drop its captured guard, cause no wake or retry, and leave the later timer able to fire once. After success, a retained JavaScript function reference must reject a second invocation. It does not patch `window.setTimeout` or affect other pages.

From the repository root, with the locked wasm-bindgen CLI version matching the fixture (0.2.130), the installed wasm target, and the dependencies already cached:

```sh
export CARGO_TARGET_DIR=/tmp/sumie/web-deadline-browser-target
cargo build --offline --manifest-path crates/fusuma-platform-web/tests/deadline-browser/Cargo.toml --target wasm32-unknown-unknown
mkdir -p /tmp/sumie/web-deadline-browser/pkg
wasm-bindgen --target web --out-dir /tmp/sumie/web-deadline-browser/pkg /tmp/sumie/web-deadline-browser-target/wasm32-unknown-unknown/debug/fusuma_web_deadline_browser_regression.wasm
cp crates/fusuma-platform-web/tests/deadline-browser/index.html /tmp/sumie/web-deadline-browser/index.html
cd /tmp/sumie/web-deadline-browser && python3 -m http.server 8766 --bind 127.0.0.1
```

Open `http://127.0.0.1:8766/` in a browser. The `<pre id="result">` must reach `data-state="pass"`; `fail` gives the error. Stop the server after the check. The fixture tests closure ownership and the actual browser's success timer; it does not boot a Fusuma app or exercise its console-error branch. A separate integrated page test should check the host's scheduling and visible console error.

On this change's Apple Silicon macOS run, a manager-owned Chrome instance returned `data-state="pass"`; the module and wasm loaded with HTTP 200. Two separately compiled manual mutants—flipping the cancellation guard, and dropping the JavaScript value without invoking the once callback—both returned `data-state="fail"`. This verified the private callback fixture, not the full host or browser console logging path.

The host is a page-lifetime singleton with no teardown. Already-registered deadline timers are not canceled when another frame runs or an input arrives; each fires at most once and wakes the normal coalescing animation-frame path. This patch leaves that behavior unchanged; it does not claim to deduplicate or retire timers early.

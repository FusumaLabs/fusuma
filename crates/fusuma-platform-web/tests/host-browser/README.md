# Actual web host browser regression

This fixture loads the **actual `fusuma-showcase-web` gallery and `fusuma-platform-web` host**, not a copy of the input code. It tests the CPU path, the semantic DOM copy, and (when a real WebGPU adapter is available) destruction of the real `GPUDevice` and the resulting CPU canvas replacement. It adds no production test API or dependency. Nothing here has run until the results and environment are recorded.

## Remote Chromium evidence

The manually dispatched **Web host browser evidence** workflow builds the actual GPU-enabled gallery, forces its CPU renderer in Chromium, and runs this fixture's complete synthetic suite. It separately queries Chromium's accessibility tree for the selected semantic field, sends a browser-injected trusted Backspace to the outside field, and runs the existing private-module deadline browser fixture. The job fails for missing/failed/skipped checks, missing Chromium or build inputs, changed source/artifact hashes, browser errors, or missing provenance. It does not silently turn an unavailable capability into success.

The Nushell driver (`scripts/ci/web_host.nu`) owns source/tool preflight, artifact hashes and receipt validation; the JavaScript next to this fixture is limited to its Chromium/CDP browser adapter and browser-specific policies. The `preflight.json` record binds a clean checkout to the dispatch commit and run/attempt, tools and browser; `result.json` includes the checks, CPU subresults, AX nodes, and SHA-256 hashes of both generated packages. Only these JSON records, the browser receipt and a possible browser failure record are uploaded, for seven days; browser profiles and screenshots are excluded. Compare the workflow's commit/run identity before using its evidence. A failed/incomplete workflow or missing result artifact is not a pass. These are test logs with synthetic values, not a place to record personal or operator-entered data.

This remote run **does not** test GPU loss or an OS IME, physical keyboard/touch, screen reader, full accessibility conformance, or the real host's deadline registration/console-error path. The private deadline fixture covers its private Rust callback modules only. Browser-injected `isTrusted` input is not proof of physical input. Preserve the separate owner-operated checks below and keep AUD-04/AUD-08 open until their remaining acceptance evidence is obtained. The workflow and driver must first be dispatched and reviewed; source-only unit tests do not establish that the workflow runs successfully.

## Build and serve

The classification and assertion helpers can be checked without a build or browser:

```nu
node --test crates/fusuma-platform-web/tests/host-browser/result-policy.test.mjs
node --check crates/fusuma-platform-web/tests/host-browser/host-regression.js
```

Do **not** build until the parent grants the exclusive Cargo slot and at least 22 GiB is free. The operator must monitor space and stop the owned build below 16 GiB; the repository-wide absolute floor is 14 GiB. Use the already-installed wasm target, the locked dependency cache, `wasm-bindgen 0.2.130`, no network, an owned target directory and at most two jobs. The following commands are for a later authorized run from the worktree root; they are not a claim that a build has run:

```nu
with-env {
    CARGO_TARGET_DIR: /tmp/sumie/audit-web-host
    CARGO_BUILD_JOBS: '2'
    CARGO_NET_OFFLINE: 'true'
    CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS: '-Ctarget-feature=+simd128'
} {
    ^cargo build --offline --locked --release --target wasm32-unknown-unknown -p fusuma-showcase-web --features gpu
    if $env.LAST_EXIT_CODE != 0 { error make {msg: 'gallery build failed'} }
    ^wasm-bindgen /tmp/sumie/audit-web-host/wasm32-unknown-unknown/release/fusuma_showcase_web.wasm --target web --no-typescript --out-dir examples/showcase-web/pkg
    if $env.LAST_EXIT_CODE != 0 { error make {msg: 'wasm-bindgen failed'} }
}
```

These commands do **not** enforce disk limits or artifact freshness automatically. Before and after building, record and compare the HEAD, staged and unstaged diffs, every untracked source/fixture file's content hash, Rust/Cargo and wasm-bindgen versions; if anything changed, rebuild. Record SHA-256 hashes of `examples/showcase-web/pkg/fusuma_showcase_web.js` and `fusuma_showcase_web_bg.wasm` and recheck source and artifact hashes before serving. Missing or changed evidence is an invalid run, not a pass. The generated `pkg` is ignored and can otherwise silently be stale.

After parent authorizes browser use, serve the worktree root with an existing static server bound **only to 127.0.0.1:18767**, then open:

```
http://127.0.0.1:18767/crates/fusuma-platform-web/tests/host-browser/?page=Text&still=1&stats=1&renderer=cpu
```

Use a foreground tab and a viewport large enough for the Text-page field to be on screen. `ready()` identifies an input whose initial value is the gallery model's `Hello` and then pins its numeric `data-fid`: the first input in the whole semantic tree is normally the sidebar filter, not the Text-page field. In DevTools or parent browser automation, run:

```js
const cpu = await hostAudit.runCpuSuite();
console.log(JSON.stringify(cpu, null, 2));
```

This bounded, sequential suite runs CPU startup, semantic names/focus, overlay composition, hidden-textarea composition, canvas Tab, pointer refocus, touch refocus, and outside keyboard/focus. Tab must select a different semantic control, pointer/touch must focus the specifically intended field from a different initial control, outside keyboard must neither consume the event nor change host text, and outside focus is checked after an observed new host frame. It returns **pass only if all ten steps pass**, `incomplete` when no step failed but any was skipped, and `fail` for a failed/missing/malformed/aborted step. A 15-second per-case timeout aborts the remaining cases; reload before any further checks because the timed-out browser callback cannot be canceled. Capture the full returned object and console; do not report the outcome of the last individual check as the suite outcome. Individual methods remain available for investigating a failure, starting on a fresh page.

Source-only hypothesis for the baseline: after a semantic field has app focus, `externalKeyboard()` may detect a consumed outside Backspace or a changed host value, and `externalFocus()` may detect focus stolen by the hidden textarea after a host frame. The document listener currently routes based on the app's `wants_text`, while `sync_text_area` moves focus unless the active element is the textarea or semantic copy. These are hypotheses until reproduced in this exact page. Separately, `semanticNames()` checks that every enabled Text-page input has an explicit, durable DOM label (`aria-label`, resolvable `aria-labelledby`, associated label, or title); placeholder alone is not treated as sufficient. Source currently appears to generate the first Text field without a hint/name, but this must be verified against the actual loaded page and its surrounding semantics, not asserted as a screen-reader result. Do not patch the production guard or accessibility mapping merely because the source suggests it. Preserve full returned objects, initial renderer, browser console and screenshot on failure; rerun the same scenario after the fix.

Owner-operated trusted-input checks: on a fresh page run `hostAudit.startTrace()`, then with the Text field focused press Tab and Shift+Tab and confirm focus follows the host controls without leaving the document unexpectedly. Click the visible outside input, type `abc`, press Backspace, and verify its value is `ab` while the gallery text remains unchanged; resize the window and confirm focus stays outside. Click the visible canvas field and verify typing reaches the gallery; repeat with a physical touchscreen on a touch-capable device. Finish with `await hostAudit.stopTrace()` and save the returned event log, page URL, browser/OS, hardware method, and actual displayed values. The trace is opt-in, local, limited to 256 events and records event type, target, `isTrusted`, `isComposing`, selected non-printable key names, input type, text **length** (not typed content), cancelability and post-dispatch `defaultPrevented`. A truncated trace is incomplete evidence. `isTrusted: true` distinguishes browser-delivered input from `dispatchEvent`, but is not by itself proof of a physical keyboard (automation can generate trusted events). Compare the trusted trace and observed edit against a separate fresh-page synthetic run; never infer physical input from a synthetic pass.

The two composition scenarios use **synthetic, untrusted** `CompositionEvent`s. They check that an update does not prematurely commit, the final value contains one insertion immediately and after a delay, the semantic DOM element is retained, and the correct input control retains focus. The hidden-textarea case delivers a following input only with an empty buffer; synthetic events do not perform browser value mutations. These tests do **not** inspect the drawn preedit, exercise all browser event orders, or demonstrate a real OS input method, mobile keyboard, screen reader, or composition candidate window.

On another fresh CPU page, run `await hostAudit.ready(); await hostAudit.compositionTrailingInput()` to stress a synthetic sequence where `compositionend` is immediately followed by `beforeinput` with `inputType=insertText` and identical content. It must not be reported as a native IME reproduction: first record whether an actual browser/OS/IME generates that ordering. If the check fails, capture the value and event trace, and investigate before changing production. A normal composition pass does not imply this stress case passed. For real IME evidence, start a separate trace on a fresh page and use an actual OS input method with human interaction. Record OS, browser, input method, visible composition update/commit/cancel, cursor, selection, blur and repeated input; then stop the trace. Save each event's trust flag, event order and final displayed text. In particular, inspect `compositionend` followed by any `beforeinput`/`input` for double commit, but do not assume event order is identical across platforms. A synthetic composition pass must be reported separately. Similarly, a semantic DOM test is not a screen-reader pass.

## GPU-loss and retired input

Open a **fresh** page with `?page=Text&still=1&stats=1&capture-gpu=1` (no `renderer=cpu`). Then:

```js
const gpu = await hostAudit.runGpuSuite();
console.log(JSON.stringify(gpu, null, 2));
```

This separately reports startup and device loss; each case has a 40-second bound. Any skip makes the suite `incomplete`, not passed. A timeout aborts and requires a page reload. CPU synthetic/DOM success, real GPU-loss success, physical input and OS IME are separate results; none implies the others.

`skip` is permitted only when `navigator.gpu` is absent or every actual adapter request returned `null`, with no GPU device activity and an actual CPU renderer. Missing capture query, forced-CPU query, broken interception, request exception, an available adapter followed by CPU fallback, a missing device, unexpected loss reason, and timeout are **failures**, never skips. These classifications are independently tested by `node --test result-policy.test.mjs`. This test page alone wraps `GPUAdapter.prototype.requestDevice` before importing the actual host, retains the original device, and calls its real `destroy()`. The real `device.lost` promise must resolve with reason `destroyed`; the old canvas must be detached and replaced with a CPU canvas. With `?stats=1`, the fixture waits for a stable frame count, sends synthetic move/down/up to the old canvas, and requires unchanged focus and frame count as well as an uncancelled down. A live-canvas down must be cancelled and produce a later host frame. A failure to reach a quiet window is a **failure**, not a skip; rerun under controlled conditions and investigate. A spontaneous unrelated wake during the observation can also make this test fail. Mouse events are synthetic; this does not verify physical pointer delivery. The wrapper must never be copied into production.

Each named check returns `{name, outcome, detail}`. `outcome: fail` must be investigated, not counted as success; `outcome: skip` is missing evidence, not a pass. Check browser console/network and save CPU/GPU, browser version, adapter, page URL, results, console errors and any unavailable scenarios. Close the page, terminate only the fixture server, and leave generated `examples/showcase-web/pkg` out of Git. The app intentionally owns its page for the lifetime of the wasm instance, so each scenario that modifies startup needs a page reload.

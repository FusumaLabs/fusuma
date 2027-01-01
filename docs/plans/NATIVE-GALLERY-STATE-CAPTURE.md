# Native state capture producer (pending execution and review)

`examples/gallery/tests/state_capture.rs` provides two native CPU Sumie test
producers. The first opens the **real gallery Text page** in Fusuma/Washi and
Cyberdeck, light and dark, at 360×640 and 1024×600. It checks the actual Text
field's semantics, pointer focus, keyboard traversal back to the same field,
unchanged geometry, and the expected keyboard-only inset pixel against the
pointer-focused frame. At 360×640 it also requires visible, named `Prev` and
`Next` gallery buttons. It saves the keyboard-focused page, including compact
navigation. It does not activate navigation or validate every page.

The second producer builds a **standalone toolkit component scene**, not a
Gallery page, in the same designs and modes. The scene places selected and
unselected disabled segments alongside an enabled selected segment. It checks
the disabled selected semantic and activation state, and compares actual
pixels with the same segment deselected. The scene is 360×240.

Together the tests intend twelve PNGs. They do not test hover/press, all
palettes, tuning extremes, wide segment scenes, screen-reader interaction,
physical screen DPI, compositor, GPU or browser rendering. No image is a
visual-acceptance decision.

## Building and capturing

With an authorized build slot and approved exact offline inputs, build the
integration test at the exact intended commit, for example:

```text
cargo test --locked --offline -p fusuma-gallery --test state_capture --no-run --message-format=json
nu scripts/visual/native_gallery_states.nu /absolute/test-executable /tmp/new-state-captures --expected-sha <full-commit-sha>
```

Select the executable from the matching Cargo compiler-artifact JSON record,
not a guessed filename or same-version binary; retain the build command,
toolchain, source SHA and compiler-artifact receipt separately. The script
requires a clean exact-SHA worktree, a **new** destination, exactly one named
successful line from each producer, and twelve regular PNG files with expected
IHDR dimensions. Each producer uses `create_new`, so it never overwrites an
existing file. The script records source, lockfile, executable, logs and PNG
hashes in a `captured-not-reviewed` receipt, and rechecks source, lockfile and
binary after capture. It does **not** authenticate the binary/source binding,
decode images, or verify dependency origin; its PNG header checks can accept
corrupt or blank files. A failed run leaves partial output for diagnosis; use a
new destination for a retry.

Inspect the rendered PNGs themselves for legibility, focus contrast, clipped
text, selection cues, narrow/wide and light/dark tonal and hard-edged variants;
record reviewer, observations and exact file hashes separately. Until that is
done, the [state inventory](GALLERY-STATE-INVENTORY.md) remains open. Synthetic
script tests use fabricated IHDR bytes and are not visual evidence.

The initial implementation was formatted and its Nushell contract tests ran
locally, but the Rust integration test has not been compiled or run and no
capture or image review has occurred. The local offline cache lacks required
exact archives; no dependency was fetched or lockfile altered for this work.

## Opt-in hosted capture

The manual-only GitHub workflow `Native gallery state capture (manual exact
SHA)` calls `scripts/ci/gallery_state_capture.nu`. Supply the full dispatched
commit SHA. The hosted runner uses a new private Cargo target, runs a **locked**
Cargo build (hosted Cargo may download the exact lockfile dependencies), and
selects the integration-test executable only from the unique matching Cargo
compiler-artifact JSON record. It rejects a dirty or mismatched checkout,
non-fresh output/target paths, and an executable outside the target; source,
lockfile and executable are rechecked after capture. The workflow retains PNGs,
producer logs, Cargo JSON/stderr, Rust toolchain versions and a hash receipt as
an artifact, including partial logs on failure. Cargo's artifact association is
build provenance, not an independently authenticated builder or dependency
source. It is not a release, screen-reader, device or visual approval gate.
The receipt remains `captured-not-reviewed`; a person must inspect the images.

An equivalent Gitea workflow is declared, but has not been dispatched: its
runner and artifact-service parity are unverified. Do not treat it as available
without checking the actual Gitea runner and artifact service. Offline local
builds still require the approved cached inputs.

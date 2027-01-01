# Native state capture producer (pending execution and review)

`examples/gallery/tests/state_capture.rs` provides three native CPU Sumie test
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

The third producer builds a standalone 360×240 **selected tab hover** scene for
Fusuma/Washi and Cyberdeck, both light and dark. It creates two tabs, verifies
their selection semantics and bounds, sends a pointer move to the selected tab,
checks its actual hover/selection state, and compares selected-hover pixels with
the same hovered tab after deselection. Fusuma additionally requires its
selected-hover pixels to differ from selected-idle pixels. Cyberdeck's selected
tab style does not promise a distinct hover fill, so the state witness and the
selected-versus-deselected comparison are not a claim of hover feedback there.

Together the tests intend sixteen PNGs. They do not test tab press, all
palettes, tuning extremes, wide component scenes, screen-reader interaction,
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
successful line from each producer, and sixteen regular PNG files with expected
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

## Reviewed hosted baseline

[GitHub capture 53062537785](https://github.com/FusumaLabs/fusuma/actions/runs/53062537785)
passed both named native CPU producers at
`e134faa317aeac9c7823aaf02238d79463d15894`. Twelve decoded PNGs were reviewed in
three contact sheets; exact original image hashes are in the run artifact's
`receipt.json`.

- At 360 × 640, Prev and Next were visible and separated from the Text title
  in both designs and modes. The keyboard-focused field had a visible outline
  separate from the unfocused field.
- At 1024 × 600, the focus cue remained visible beside the unfocused field
  with the sidebar expanded, in both designs and modes.
- The isolated segments retained a selection cue in all four captures:
  Cyberdeck hatch and outline, Fusuma outline. Disabled labels were visibly
  muted; Fusuma's disabled outline was subtler than Cyberdeck's.

Review is limited to these captures, not contrast compliance, tuning extremes,
other pages, or assistive technology. Gitea capture remains unverified.

The selected-tab producer and its revised receipt inventory require fresh
exact-SHA hosted compilation, capture and visual review; script fixture checks
alone are not real pixels. Local offline cache lacks required exact archives;
no dependency was fetched or lockfile altered for this change.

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

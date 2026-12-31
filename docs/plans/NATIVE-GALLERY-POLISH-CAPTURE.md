# Native gallery polish capture (inventory, not approval)

`scripts/visual/native_gallery_polish.nu` drives **existing** `fusuma-gallery`
libtest capture producers. It writes a reproducible inventory to a **new**
directory; it neither makes a baseline nor judges visual quality. It is not a
replacement for an operator actually looking at the PNGs.

## Fixed coverage

| Test producer | Required image | Design / mode | Screen in pixels | State |
|---|---|---|---|---|
| `tests::every_page_draws_in_the_fusuma_design_in_both_modes` | `fusuma-{dark,light}-Buttons.png` | Fusuma / dark and light | 1024 × 600 | post-selection |
| `tests::every_page_draws_in_the_cyberdeck_design_in_both_modes` | `cyberdeck-{dark,light}-Buttons.png` | Cyberdeck / dark and light | 1024 × 600 | post-selection |
| `tests::the_responsive_pictures_are_written_when_asked` | `r-small-phone-Buttons.png` | default Fusuma / dark | 360 × 640 | post-selection |

All producers use native **CPU Sumie**, `Screen::new` scale **100%** (one
pixel per logical pixel), and their existing default density: the recipe
removes `FUSUMA_SHOWCASE_COMFORTABLE`. The responsive producer is explicitly
limited to the Buttons page. Scale 100 is a software logical scale, **not an
observed physical display DPI**. The first two tests navigate using their
existing helper (which can focus the sidebar); post-selection does not claim a
specific focus, hover, pressed, or disabled state. The responsive producer
selects the page directly. The renderer is offscreen, not a desktop-window,
compositor, GPU, browser, or physical-device screenshot.

The [gallery state inventory](GALLERY-STATE-INVENTORY.md) enumerates the
recipe-only and open design/mode/viewport/state combinations. The inventory is
intentionally narrower than design-system acceptance. It does
**not** capture Cyberdeck narrow, other palettes, Home, selected-tab hover,
press, keyboard focus, disabled controls, size/shape extremes, or platform
input. Obtain and inspect those separately; do not call this recipe a complete
visual gate.

## Run (only with an authorized build and capture slot)

1. In a clean detached worktree at the exact intended commit, build the existing
   test binary with the project's locked toolchain. For example, with the
   shared Cargo slot granted and the dependency cache complete:
   `cargo test --locked --offline -p fusuma-gallery --lib --no-run --message-format=json`.
   Select the executable from the matching `compiler-artifact` record; do not
   guess a stale binary path. Keep the Cargo output and build environment as a
   separate build receipt. An identical version number is not provenance.
2. With no other renderer/capture job sharing the slot, run:
   `nu scripts/visual/native_gallery_polish.nu /absolute/path/to/test-binary /tmp/new-polish-capture --expected-sha <full-commit-sha>`.
   The parent directory must exist and the output path must not exist, even as
   a symlink. A failure leaves partial files for diagnosis; choose a fresh path
   for a retry. The recipe never deletes them.
3. The receipt binds `HEAD`, `Cargo.lock`, the supplied executable and each PNG
   to SHA-256 digests, records exact producer names, fixed args, capture labels,
   output dimensions and hashes of each producer's stdout/stderr. Each producer
   must report exactly one passing named test, and every required image must
   be a regular file with a PNG signature, IHDR and expected dimensions. Header
   checks are **not image decoding** and do not rule out a corrupt or blank
   image. The receipt is explicitly `captured-not-reviewed`.
4. Open and inspect the real PNGs. Record reviewer, exact file hashes,
   observations and any defects separately. Check tonal and hard-edged
   designs, dark/light, narrow and wide, plus default/extreme settings and
   applicable interactive states. Mark each unrendered or undriven case open.

The recipe verifies a clean source tree before and after the captures and
rechecks source SHA, lock and executable hash. These are consistency checks
for trusted stable inputs, not an attestation that the supplied executable was
built from that source, that dependencies or fonts are authentic, or that the
underlying test really paints the named design. The caller must independently
bind the compiler artifact and build receipt to the exact source. No remote
publication or visual approval is implied by a generated receipt.

Synthetic script controls exercise fixed labels, image inventory, missing and
wrong-size headers, symlinks, fresh output, and zero/duplicate/failed test
selection; their fixture bytes are **not real screenshots**. Real builds,
captures and visual inspection remain separately required.

A separate [native state producer](NATIVE-GALLERY-STATE-CAPTURE.md) is prepared
for keyboard-focused Text fields, compact navigation and a standalone disabled
segment component scene. Its implementation and recipe are not proof that
those cases have been captured or visually reviewed.

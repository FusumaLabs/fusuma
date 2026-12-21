# Fusuma 0.4.0 audit closure

The next release is **0.4.0**, not 0.3.2. The audit’s `68512b1` branch snapshot is historical. This tracker starts from merged source at `706b89e`; merged does not mean tested or closed. Keep the existing renderer and preserve antialiasing and no-alloc/no-std configurations. Fusuma is pre-1.0: make proven improvements the default across the project. Replace obsolete APIs and behavior directly; do not add compatibility shims, parallel legacy paths, or opt-ins just to avoid breaking changes. Keep options for genuinely different use cases, not as a substitute for choosing a good default. Document intentional breaks and verify the replacement in CI. Fusuma owns code and CI; consumers own acceptance in their apps. Record exact commits and evidence as items close.

## Rendering and text

| Finding | Baseline and remaining work |
| --- | --- |
| Q1: sharp UI rules | Chart rules and selected orthogonal radar spokes are merged. Audit dividers, table and window borders, underlines, focus indicators, and straight icon geometry. Snap only appropriate physical edges; preserve intentional curves and diagonal AA. |
| Q2: DPI and presentation | Opt-in desktop diagnostics are merged. Finish coverage for live typography and the presentation diagnostic view; distinguish queued handoff from displayed pixels. |
| Q3: ink and repaint | Signed runtime mask bounds and a retained/full label comparison are merged. Confirm regressions; use advance for layout/caret and ink for paint/damage where appropriate. Preserve intentional clips. Cover unsupported modes explicitly. |
| Q4: font size and line height | Explicit shaping and CPU drawing are merged. Nonnegative fractional letter spacing (`ce941ab`) shares its request across shaping, measurement, CPU paint and edit geometry. Use coherent metrics by default across widget layout, drawing and editing, even if wrapping and row heights change. Custom tracking and numeric figure styles remain deliberate choices. Verified non-CPU coverage remains open. |
| Q5: text quality | Limited combining-sequence wrapping is merged, not full grapheme/shaping-cluster support. Run diagnostics (`f846fe8`) report actual shaped faces and glyph-zero counts, not the reason a face was selected. Confirm merged tracking and diagnostics in CI; close wrapping, real medium/semibold, variable axes and optical sizing, hinting modes, tabular figures and configurable OpenType features. Track rich spans, baseline grids and adaptive typography separately under this release scope. |
| Embedded atlas sizes | `e3b9511` compares generated coverage-file bytes and glyph/kerning counts; the retained example is historical and its build provenance is unverified. Record linked target flash costs before changing strikes or defaults. Do not equate embedded atlas quantization with desktop runtime text. |
| Q6: animated rendering | Incremental/full pixel fixture is merged; confirm completed-frame comparisons and scope of dynamic vector results. Keep timings separate from pixel correctness. |
| Q7: bitmap color fonts | Draft PR #4 is isolated. Close CPU/GPU fixture failures, strike and allocation bounds, and fallback/format parity before merging. |
| Q8: asymmetric shadows | CPU implementation is merged. Confirm uniform preservation, RGBA8/RGB565, clipped GPU fallback, and capacity coverage. |
| ENG-10: extreme transforms | Bounded scratch-edge regression is merged. Extreme-coordinate precision and oversized scratch semantics remain unresolved. |
| W9: translucent icon overlap | Known reproduced discrepancy remains open. Do not hide or loosen the regression. |

## Layout and performance

- **Q10 / Tsubo:** preserve the authentic 10-case Chromium capture; expanded manifest is not a capture. Wrapped-row reverse with RTL cancellation and natural equal-track span rounding are merged; `fa30540` updates the centered asymmetric-margin oracle without changing production. Confirm both allocation modes in CI. Close remaining RTL and logical edges, intrinsic tracks, `minmax()`, baseline groups, indefinite and wrapped percentages, optional wider grid occupancy, scratchless dense performance, and broader browser corpus in both allocation modes. Record intentional supported-domain boundaries explicitly rather than passing missing or stale cases.
- **Q9 / GPU tail latency:** merged harness has no new results. Run matched pixels and completed frames with exact source/build provenance, raw AB/BA samples and tail statistics. CPU wall time through a device wait is not a GPU timestamp or presentation latency.
- Keep registry rehearsal, adapter evidence, and benchmark claims separate from historical worktree results. GPU surfaces and clip rollover are already merged; do not describe them as release-branch-only.

## Consumer follow-ups and release gate

- Gizmo: hover repaint remains unverified; hosted sRGB render views are opt-in (`71fcb47`). PropertyGrid: static read-only, controlled mixed booleans (`6c86128`), and text-field error associations for AccessKit/HTML (`82a69f2`) are merged. Broader mixed/validation editor coverage and width responsiveness remain open; consumer acceptance is not established. Web focus/composition: fixture merged; do not report synthetic composition as OS IME evidence.
- Merge finished slices promptly, then resolve CI failures on the integrated tree. Do not close a finding merely because its fixture, API, or diagnostic landed.
- Before releasing: close every finding above, obtain green CI on the exact final commit, reconcile published crate versions and mirror state, and record consumer feedback without claiming independent local acceptance. No tag or publication before those conditions are met.

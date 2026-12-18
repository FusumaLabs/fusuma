# External audit queue (2026-12-17)

External findings, not all independently reproduced. Work in the order below; each package needs focused tests, the project gate and evidence. A1/A2 were implemented in `ce96c13` and passed the layout gate.

| | Package | Scope |
|---|---|---|
| [x] | A1. Grid overlap (`ce96c13`) | Column-9 Taffy regression passes and row-span occupancy is allocation-free. `ce96c13` also introduced a column-count clamp; `4e866fe` restores the u8 range and treats a row span crossing into zero-based column 16 as one row. Cursor size and the ≤8-column speed comparison are below. |
| [x] | A2. Skip bisection (`ce96c13`) | Padded fills: 20 to 1 solver passes. Trial with a conservative rounding envelope preserves old placed results; differential and Taffy tests pass. |
| [x] | A3. Chip testing (`6831ce2`) | CI tests the no-alloc library and array-only RGB565 scene plus 512 seeded rectangle/path scenes against a scalar reference, both bare and with `fonts,icons`. Reference clip/rectangle predicates and renderer clipping/alpha mutants were killed. Quality gate and release workspace pass; no hardware run. |
| [x] | A4. Raster API (`6831ce2`) | `rg` and CodeGraph found the old `flatten`, `fill_spans`, `stroke_quad`, `clip_segment`, `rounded_rect` and their types used only by their own tests. The dead implementation and those tests were removed; `raster` is private. Public renderer/target APIs remain for callers. Rustdoc with warnings denied passes. |
| [ ] | A5. GPU shift | Implement GPU `shift_area`. |
| [ ] | A6. GPU lifecycle | `Gpu::resize` without rebuilding the engine and device-lost handling. |
| [ ] | A7. CPU coverage and blur | u64 corner coverage and division-free box blur, bit-equal to `blur.wgsl`. |
| [ ] | A8. Buffer reuse | Reuse transform scratch, `alone_back` buffers and `with_paths` storage. |
| [ ] | A9. Path cache | Make the GPU path cache independent of translation. |
| [ ] | A10. Layout and strokes | Wrapped-line grow/shrink/justify and `StrokeStyle` (caps, joins, dashes). |

## Findings to triage

- **tsubo:** missing wrapped-line grow/shrink/justify; whole-only Percent; `tree::Style` lacks Intrinsic, sticky, scroll and hide; TSUBO's claim that the tree returns content extent is wrong; `u128` in solve is software arithmetic on 32-bit; full Style copies in `in_flow`, `Kids::cell` and `width_in`, including rebuilt children on lines over eight. A1 (`ce96c13`) clamped equal grids above 16; `4e866fe` restores the count and bounds only row-span occupancy. A child extending beyond column 15 spans one row, unlike Taffy; explicit heights can still overflow. On the 64-bit development host, `Cursor<u16>` is 432 bytes and `Cursor<usize>` 968, against the original eight-column cursor's 240 and 520. The `speed_of_a_long_grid` release bench, with forced rebuilds in alternating worktrees, measured 47–48 ns/child on ≤8-column row spans before and 47–49 after (within 5%; one busy-host comparison). The earlier 64-column prototype missed both budgets and was not shipped. For `4e866fe`, same-sitting ≤8-column row spans measured 51–55 ns/child before and 50–53 after; cursor budgets remain 432/968 bytes. `wrap.rs` mutation run: 263 caught, 0 missed, 14 unviable, 19 timeouts. Debug/release tsubo, the layout gate, workspace all-feature clippy with warnings denied, and five 40,000-case `walks_agree` seeds in both feature sets passed.
- **sumie CPU:** off-clip edges count toward the 160-edge limit; coordinates past 2^23; `box_blur` 48 divisions/pixel; u128 sqrt per corner pixel; shadows blur four channels; transform scratch about 44 KB per draw; `with_paths` only for fill/stroke_path; `alone_back` allocates; no opaque image path; glyph cache flushes whole; no stroke caps/joins/dashes; fill_path even-odd only; no RGB565 dither; gradient straight alpha; no variable axes; transformed text at 1x; blend layers not isolated.
- **sumie GPU:** no `shift_area`; resize rebuilds engine; no device-lost handling; non-translation transforms fall to CPU; path cache keyed by offset; five submits per faded layer and eight or more per blur; shadows, squircles and radial gradients re-uploaded per draw; large un-kept pictures fall to CPU; 8192 texture limit; `quad.wgsl` `root()` f32 sqrt past 181 px; `Sumie::auto` unused; no GPU benchmark/counters.

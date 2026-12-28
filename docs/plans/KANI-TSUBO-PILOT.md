# Tsubo and Sumie Kani verification

**Status:** The original nine harnesses passed a hosted run; the three new
extended-grid harnesses await their first verifier verdict. The GitHub-hosted workflow is
scheduled weekly and manually dispatchable on an exact commit. It installs
Kani 0.69.0 on a disposable Linux runner; it is separate from tests, MSRV and
release gates. The Gitea workflow explicitly reports unavailable. The new extended-grid harnesses must reach the dispatched ref before they can be verified; their runtime and verdict remain unverified.

Each named harness is run separately, from a clean tracked checkout, against
its actual production function. The runner retains full verifier stdout and
stderr, an outcome per harness, and source/tool provenance, even on failure.
Every harness must finish successfully; a nonzero exit, missing success verdict,
600-second per-harness timeout or missing artifact is not a pass. The driver requires Kani 0.69.0,
uses fetched locked dependencies offline and does not change ordinary production
dependencies. Explicit loop bounds include Kani's unwinding assertions; the
loop-free harnesses require no unwind limit. The bounded domains are:

| Harness | Input domain | Checked property |
| --- | --- | --- |
| `tsubo_definite_fill_conservation` | 3 weights 0–7, positive total, room 0–255 | Widths bounded by room; widths plus remainder conserve room. |
| `tsubo_definite_fill_eight_tracks` | 8 weights 0–7, positive total, room 0–65535 | Each width bounded, conserved sum, no remainder. |
| `tsubo_rect_intersection_membership` | Arbitrary i32 origins, u32 sizes and i32 point | Intersection membership iff membership in both inputs; nonempty overlap contained in both saturated rectangles. |
| `tsubo_extended_batch_short_{output,scratch,extents}_atomic` | Two valid axes with 2 and 1 tracks; each selected proof covers one short buffer kind, with all original symbolic short lengths and arbitrary uniform initial slot values | The exact short-buffer error and all caller backing arrays remain unchanged. All three named verdicts are required. |
| `tsubo_extended_batch_late_invalid_atomic` | Valid first axis; second axis has zero weight or overflowing fixed sum; arbitrary uniform initial slot values | The indexed late-axis error is returned before any output, scratch or extent writes. |
| `tsubo_extended_batch_success_contract` | Two axes, each with a fixed and positive fractional track; minima 0–15, weights 1–4, available 0–63, gaps 0–3; arbitrary uniform initial slot values | Batch prefix equals separately sized production axes, tails preserved, minima and fixed values held, extents equal sums and obey available-or-minimum bound. |
| `sumie_rgb565_mix_exact` | All u16 source and destination and u8 coverage | Real `mix565` equals a separately expressed per-channel rounded source-over reference. |
| `sumie_visible_row_index_bounds` | x −128..128, run and row lengths 0..128 | Exact interval; skip and slice endpoints stay within run and row. |
| `sumie_rgba_blend_opaque_exact` | All opaque RGBA8 source/destination channels and u8 coverage | Actual premultiplied RGBA blend equals channel reference, including opaque alpha. |

Limits are assumptions of the proof, not production limits. The definite-fill
claims do not prove CSS semantics or scratch-capacity behavior. The RGBA proof
does not cover translucent source-over, frame lifecycle, or other pixel paths;
the row proof does not cover unbounded `usize` inputs. These are CPU integer
properties: GPU shaders, device drivers, GPU/CPU parity, presentation, mobile
integration, performance, and timing are **not verified** here. Symbolic
coverage is not a substitute for independent browser, renderer, or physical GPU
tests. No successful Kani verdict is claimed until a hosted run actually passes.

On an approved disposable Linux runner install `kani-verifier` version 0.69.0,
run `cargo kani setup`, `cargo fetch --locked`, and invoke
`nu scripts/ci/kani_tsubo.nu <full-commit> <new-absolute-output-directory>`.
A clean checkout and full exact SHA are mandatory; retain the resulting directory.


Hosted run 51964573755 at `83829f8c` timed out after 600 seconds in each
of the three extended-axis harnesses, with no verifier verdict. The existing
three-rectangle damage harness independently timed out; the fifth-rectangle
harness passed. The ordinary deterministic examples exercise the same extended
assertions and do not substitute for a verifier verdict. The three extended-axis
bounds were changed from 16/16/24 to 6/6/6 to reduce unwinding of their bounded
arrays and two-track axes; unwinding assertions remain enabled. This is a
runtime hypothesis, not a proof or a guarantee that 6 is sufficient. A hosted
exact-SHA rerun must prove all assertions and demonstrate sufficient unwinding;
a timeout or unwinding failure remains a failure. The success harness covers a two-axis, two-track-per-axis
shape (one flexible track per axis), not arbitrary counts, multiple competing
fractions, trees, spans, layout placement or all `u32` arithmetic. The atomic
harnesses cover three-track batches with uniform-but-arbitrary initial values,
not every batch shape. The single-axis comparison reuses production sizing and
therefore is a batch segmentation check, not an independent CSS reference.

### Short-buffer partitions (pending hosted proof)

Hosted `6c488860` timed out after 600 seconds on the unpartitioned short-buffer
harness; late-invalid and success verified on that exact source. Hosted
`60ea61d5` (`51984610340`) passed the output and scratch selector partitions,
but the extents partition did not return a verdict within 600 seconds. The
independent damage-three proof also failed to obtain a verdict in that run.
A timeout is neither a counterexample nor a proof.

The required output and scratch cases still use unconstrained `short`. For the
extents selector, `(short % 3) % 2` yields exactly zero or one; two required
harnesses call the unchanged full-backing-array assertion helper with those
constant lengths. The original selector and short-byte domains are thus covered
by the union. Marker and frozen remain symbolic, and unwind 6 and all unwind
checks remain enabled. The original symbolic-selector harness remains available
for comparison. The ordinary exhaustive selector/byte control checks the
mapping, but is not a solver verdict.

This split is a solver-cost experiment, not a verified speedup or passing proof.
Run `scripts/ci/kani_tsubo.nu <exact-sha> <new-absolute-directory>` on the
hosted Kani 0.69.0 runner. Also run both intentionally failing nonvacuity
harnesses `tsubo_extended_batch_extents_zero_nonvacuity` and
`tsubo_extended_batch_extents_one_nonvacuity` with the same Kani version and
inspect each failure: it must reach its specifically named `reachable extents`
assertion, rather than fail on an earlier property or timeout. These controls are
not included in the mandatory success list. No claims follow until the exact
candidate yields all required successful verdicts and both expected control
failures.

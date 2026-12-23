# Tsubo and Sumie Kani verification

**Status: suite prepared, not yet run by Kani.** The GitHub-hosted workflow is
scheduled weekly and manually dispatchable on an exact commit. It installs
Kani 0.69.0 on a disposable Linux runner; it is separate from tests, MSRV and
release gates. The Gitea workflow explicitly reports unavailable. The new
workflow must first reach the default branch for manual dispatch. Tool
installation, compatibility, runtime and the first verdict remain unverified.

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

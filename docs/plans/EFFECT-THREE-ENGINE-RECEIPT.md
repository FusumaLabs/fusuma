# Clipped blur: three-engine comparison receipt seam

This is a **synthetic receipt validator**, not an implemented three-engine
render or a new tolerance. The in-tree `vello-oracle` GPU adapter is
`vello_gpu` 0.4 (Hybrid), while the compute Vello 0.12.1 figures in
`docs/BENCHMARKS.md` are external results, not images emitted by that adapter.
Do not relabel one as the other or treat an unprovided Compute capture as a
skip that passes. The matched gallery compares Sumie with the in-tree Vello
adapter; its existing RGB mean, local-tile and alpha metrics are not a
three-engine clipped-filter qualification.

`tests/support/effect_receipt.rs` provides a reusable, test-only comparison
seam for a prospective **isolated blur with a rectangular output clip**, on an
opaque black clear. All three explicitly labeled Sumie, Hybrid and Compute
captures must be supplied, name the scene, have the same nonzero dimensions,
contain exactly `width * height * 4` bytes and include a non-black pixel.
Missing, unsupported, wrong-engine and malformed captures are errors, never
matches. RGBA comparisons include alpha and distinguish byte-exact, within a
caller-specified per-channel diagnostic bound, and mismatch. A result containing
a mismatch is not passing evidence. The test's sample bound of one is synthetic
and does **not** replace or relax any existing gate.

The validator cannot prove that the declared scene was rendered, that three
captures came from the named engines, that a non-black pixel came from the
filter, or that pixels use identical color space, premultiplication or clip
semantics. It does not authenticate receipts, run renderers, choose an
acceptable tolerance, or measure timing. Its unit fixtures are synthetic.

## Real two-backend clipped-opacity control

`tests/clipped_effect_gpu.rs` adds a separate executable control, not the
three-engine blur fixture above. Sumie GPU and in-tree `vello_gpu` **0.4.0
Hybrid** share one wgpu device and independently render opaque white through a
50% opacity group onto opaque black, with integer-aligned nonzero-origin ink
and rectangular output clip. The complete 64×48 readback from each is checked
against an independently derived half-open intersection: 18×13 gray pixels
`[128,128,128,255]`, black everywhere else. This visibly distinguishes the
clip, the content and the opacity effect; it is not a tolerance adjustment.
The test prints the actual device adapter information. It explicitly checks that
the Hybrid renderer declines a `DropShadow` request. Vello Compute is not
linked or compared, and opacity is not blur or a shadow. Readback comes from
`Gpu::read` and Hybrid's `Probe::pixel`, which triggers its scene render on the
first access; this is completion/readback, not presentation or timing.

Run on an authorized GPU host with
`SUMIE_GPU_REQUIRED=1 cargo test --release --locked -p vello-oracle --features gpu --test clipped_effect_gpu -- --test-threads 1`.
Without that variable the named GPU tests can return early when no GPU exists;
a zero-exit invocation alone therefore is not required-GPU evidence. Require
both named tests and record the exact revision and adapter. At implementation
only the independent geometry oracle was run standalone: **no Cargo build,
GPU rendering, parity, driver identity, blur/shadow comparison, or performance
verdict has yet been obtained**. If the strict expected pixels do not match,
investigate the actual backends and semantics; do not broaden the bound to make
this control pass.

## Open acceptance

A qualifying implementation must first implement an identical, independently
specified scene in each renderer: known foreground, blur parameters, rectangle
clip and clear; a second reference image must establish that both blur and clip
visibly change the output. Capture full RGBA with explicit dimensions, color and
alpha representation, exact source/dependency versions, renderer and actual
adapter/backend, completion/readback boundary, and source/binary provenance.
Reject unsupported features, empty draws or missing adapter; preserve each raw
capture. Establish the tolerance independently before inspecting the measured
images, and retain exact, within-bound and failing outcomes separately. Require
both Vello comparisons to pass that prior policy, including localized and alpha
checks at least as stringent as the applicable existing oracle. No performance
comparison until the pixel and geometry gates pass. Off-surface foreground,
backdrop filters and nested groups are distinct open cases; the surface-bounded
capture limitation in `effect_surface_fence.rs` is not fixed by this seam.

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

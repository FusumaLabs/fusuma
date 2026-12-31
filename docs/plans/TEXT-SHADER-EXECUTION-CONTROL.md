# Checked TextShader GPU execution control

`crates/vello-oracle/tests/text_shader_gpu.rs` executes the experimental range-proven TextShader WGSL emitter in an isolated compute pass. Inputs are supplied in a read-only GPU storage buffer rather than embedded as literals, and each output is a four-u32 storage entry compared **exactly** with `TextShader::shade`; no blending, texture presentation, or runtime shader route is involved. It checks the integer subset's min/max, multiply, negation, addition and subtraction with signed parameters and intermediates, clamped output around 0 and 255, `i32` arithmetic boundaries, and both implicit and explicit alpha. Every invocation is checked with `Program::contains` before WGSL is generated, and the fixture asserts that `Shader::wgsl()` stays `None`.

The API takes `x` and `y` as `u32` and the proof domain rejects negative coordinate bounds; negative **coordinates** cannot be represented here. The control checks their nonnegative domain endpoints and negative signed parameters/intermediates instead. The fixed fixtures are not a proof over all input values and do not test unsupported operators, production shader compilation/fallback, per-frame domain enforcement, clipping, presentation, or performance.

## Whole-box domain check (not routing)

`Program::contains_frame` accepts a nonempty `ShaderCx` only when both coordinate extrema and all fixed frame values satisfy the program's immutable, inclusive domain. Independent ranges make those two corners sufficient for every pixel of the whole box. It deliberately rejects empty boxes; a caller must recheck after each size, time or parameter change, and must never invoke coordinates outside the checked box. A per-pixel check remains available for other regions. This helper is not used by a renderer, does not prove workgroup bounds or correct fallback, and does not change `Shader::wgsl()`.

Rust 1.90 standalone tests compare the helper with every pixel across 40,500 small domain/frame combinations, and separately exercise empty dimensions, large unsigned values and each parameter. Compiled mutants removing either upper coordinate, the lower corner or the empty-box guard were caught. These are control tests rather than a GPU or production-routing verdict.

With the exclusive Cargo/GPU slot and a required backend:

```text
SUMIE_GPU_REQUIRED=1 cargo test --offline --locked -p vello-oracle --features gpu --test text_shader_gpu checked_text_shader_compute_matches_cpu_integer_channels -- --exact --nocapture
```

Without `SUMIE_GPU_REQUIRED`, a missing adapter is reported and skipped, not GPU evidence. On the `bad6b5b3` parent with the added fixture (source and binary hashes in the local operator receipt), the CPU fixture and required GPU compute control both passed on Apple M4 Pro / Metal. A separately compiled emitter mutant that changed addition to subtraction failed the exact GPU/CPU comparison; restored source passed. This single backend and fixed domain sample are not cross-device qualification.

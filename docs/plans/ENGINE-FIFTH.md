# Fifth audit implementation and qualification

[Diagnostic baseline](engine-audit-10d7d4f4/README.md) · [Roadmap](../ROADMAP.md). The historical reports and patches describe their pinned trees, not today's switches. Do not apply those patches to current source.

## Integrated mechanisms

- **Tsubo:** `Packer` retries the row of a known smaller footprint when both exact hints miss. This is safe because occupied cells never become free between calls. It does not skip the successful row. The three-shape regression at 1,600 items previously visited 1,281,868 rows and now checks a bound of 9,600. Independent first-fit checks include odd and shrinking scratch, unsuccessful placement followed by smaller shapes and 1–16 columns. The width prefixes fit in a checked `u32` placed row. Incomparable shapes may still require rescans.
- **Path trial:** the 256 × 4 observation table consumes promoted entries and rotates the replacement slot every 61 full misses. A matching fingerprint is not permission to reuse pixels: exact retained path/stroke equality still decides. The original 32-phase Metal fixture (32 warm frames + 256 measured) had 4,664 misses and 256 uploads; the changed trial had 1,338 misses and 82 uploads. Lap nine had 1,024 hits and no misses in the dedicated integration check. This does **not** meet the proposed two-lap target. Keep the trial off by default. See [policy](PATH-CACHE-ADMISSION-TRIAL.md).
- **Shadow trial:** four entries, 64 KiB retained payload capacity, no GPU atlas. Most pressured inserts start cold; periodic hot insertion allows adaptation. In the 12-card Metal test, warm hits were 96/96 for one, two and four styles, 64/96 for five and 46/96 for six. Enabled and disabled GPU output matched over 60 frames. See [budget](SHADOW-CACHE-TRIAL.md).
- **Text shaders:** signed division and remainder lower only when the denominator interval excludes zero and the signed minimum with −1 is impossible. Construct `sumie::gpu::text_shader::TextShaderPaint::new(&gpu, shader, domain)` once per native renderer/program and reuse it with `gpu.draw_text_shader(rect, radius, &paint, uniforms)`. The returned `TextShaderRoute` distinguishes GPU from CPU fallback. A paint owns the parsed source, and queued dispatches retain their pipelines. Out-of-domain frames, unsupported expressions and foreign renderer identity use the original CPU expression. Eligible draws use ordered compute + shaded quads, not the [synchronous adapter](TEXT-SHADER-COMPUTE-ADAPTER.md). Normal `Renderer::draw_shader` is unchanged. The clipped division/remainder ramp, layers, resize, pipeline lifetime and forced flush tests check the integrated route on Metal.

## Recovery

The eight commits through `0eeda495` include UI snapshot auto-fit, CPU isolated tile shadows, nested indexed grid coverage, matched opacity checks and CI, gallery hover, offline starter checks and the OpenPencil lock. Do not replay their individual worktree variants. Also recovered independent compositing controls from `6a0db577` without restoring its old Plus implementation, the 51% column overflow case, and the Glass raised-surface IME contrast correction (4.02:1 → 4.56:1). Historical and superseded branch variants, personal build outputs and old stashes are not integration candidates.

## Repeat checks

```sh
cargo test --locked -p tsubo --lib
cargo test --locked -p fusuma-render --lib shader_text
cargo test --locked -p fusuma-ui --features box-model,alloc --test walks_agree browser_fractional
cargo test --locked -p sumie --features icons,text --test w9_shape_compositing
nu scripts/tests/test_glass_ime_contrast.nu
export SUMIE_GPU_REQUIRED=1
cargo test --locked -p sumie --features gpu-profile,gpu-shadow-cache-trial,gpu-admission-trial --lib --test shadow_cache_scan_gpu --test text_shader_gpu_paint -- --test-threads=1
cargo test --locked -p vello-oracle --features gpu-profile,gpu-vector-trials --test dynamic_vector_bench regression_admission_cycle_settles -- --ignored --nocapture
nu scripts/ci/gpu.nu
```

## Open gates

- [ ] Recheck Tsubo stack on a constrained target and profile incomparable shape sets; no general complexity guarantee.
- [ ] Compare admission period/pressure and transient workloads at fixed memory. Keep steady-state and cold costs separate. Compare CPU shadow reuse to resident alpha masks, including opacity and clipping.
- [ ] Qualify native shader and mixed-style routes across Metal, Vulkan and WARP. WebGPU compilation is not runtime verification. Measure cold creation, steady draws and full frame completion independently before any automatic routing.
- [ ] Prototype selective dynamic coverage with CPU references, plus automatic filter bounds with old/new damage and backdrop dependencies. These are not delivered by the shader route.
- [ ] Require quiet-host paired timing and device qualification before promoting defaults. Counters and visit limits are not timing claims.

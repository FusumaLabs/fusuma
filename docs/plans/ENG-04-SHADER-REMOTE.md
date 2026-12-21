# ENG-04: TextShader parse and execution evidence

**Prepared, not run.** This slice adds no renderer optimization. It is based on `bfd5994b4202a2902c70f308622aec33a1b14c4f`; run it only after committing the fixture to a clean exact source tree. ENG-04 remains open until exact-tree correctness, mutation, paired timing and quality gates complete. Existing historical results remain identified as such; this document makes no new timing claim.

## Correctness before timing

`crates/sumie/tests/shader_eng04.rs` compares `TextShader::shade` and `shade_row` with a separately written arithmetic formula, including a zero divisor, alpha, a clipped box and the 128-pixel row boundary. It then compares rendered pixels against the scalar closure in RGB565 and RGBA8. For radial gradients it computes the 32-bit fixed-point distance independently per pixel and uses Rust's integer square root, not Sumie's threshold carry or private scalar root. The wide case requires actual below/at/above-square witnesses, crosses 128-pixel chunks and uses a clipped odd-size box. Smaller, even and single-pixel boxes are also exercised, with a transparent multi-stop gradient and background.

The radial reference deliberately uses public `Gradient::at` and Sumie's independent one-pixel `fill_rect` composition: it checks threshold selection and rendered pixels, **not** an independent oracle for gradient stop interpolation, clipping or blending. The row pixel comparison likewise shares the renderer's composition; direct colour assertions compare the interpreter to the hand formula before painting. Both tests compare exactly, without changing tolerances. Existing `fusuma-render` scalar bytecode differential and Sumie radial tests remain complementary.

On an approved exclusive remote slot, with existing dependencies, at most two Cargo jobs, separate target directories, and a supervised 14 GiB free-space floor, run the focused CPU regression before the microbenchmark. Save complete command, source, toolchain, stdout, stderr and status. Mutation-check at least row x dependence, zero-divisor behavior, each radial threshold direction, radial index selection and the threshold witness; report survivors, equivalents and timeouts separately. Run the normal quality and no-default-feature gates on the final tree. No GPU or MCU result follows from these CPU fixtures.

## Matched release process recipe

The test executable has three modes, identical 240×120 RGB565 geometry, shader, uniforms and fixture checksum:

- `parse`: parse the expression once per operation, with no timed draw;
- `reuse`: parse once before timing, then draw the reusable program;
- `parse-draw`: parse the same expression immediately before every timed draw.

Four warmup batches precede each process's recorded batches. Each mode reports parse/draw counts for those warmup and recorded loops; setup parses once in every mode, and all modes perform one additional identical checksum draw **outside** timing, neither included in those counters. The parser result is passed through `black_box`; counters and iteration overhead are included. Parse-only is not an end-to-end render, and parse-plus-draw minus draw is not guaranteed to equal parse-only. The runner alternates reuse/parse-draw AB then BA, with a separate parse process between them. It retains raw process stdout/stderr and status, checks the executable SHA before and after each process, checks source cleanliness and commit before/after, rejects incorrect counts, order and checksums, and reports raw batches, median of process medians, median of process p95s, and median paired parse-draw/reuse ratio. It requires GNU `timeout`; outputs are create-only and outside source. Hashes detect ordinary drift, not build attestation or a swap-and-restore during a process.

Example, to be run as Nushell only after the fixture is committed; replace the output path and operator observations, and preserve failures rather than overwriting them:

```nu
let root = (pwd)
let revision = (^git rev-parse HEAD | str trim)
if ((^git status --porcelain --untracked-files=all | str trim) | is-not-empty) { error make {msg: 'commit all fixture changes before building'} }
let out = '/tmp/sumie/eng04-REPLACE-UNIQUE-RUN'
if ($out | path exists) { error make {msg: 'output exists'} }
mkdir $out
$env.CARGO_BUILD_JOBS = '2'
$env.CARGO_NET_OFFLINE = 'true'
$env.CARGO_TARGET_DIR = ($out | path join target)
{revision: $revision, rustc: (^rustc -Vv), cargo: (^cargo -V)} | to json | save ($out | path join context.json)
let correctness = (do { ^cargo test --offline --locked --release -p sumie --no-default-features --test shader_eng04 independent_scalar_row_and_radial_pixels_in_both_formats -- --exact --nocapture } | complete)
$correctness | to json | save ($out | path join correctness.json)
if $correctness.exit_code != 0 or $correctness.stdout !~ 'test result: ok\. 1 passed;' { error make {msg: 'correctness failed or test was absent'} }
let built = (do { ^cargo test --offline --locked --release -p sumie --no-default-features --test shader_eng04_bench --no-run --message-format=json } | complete)
$built.stdout | save ($out | path join cargo.jsonl)
$built.stderr | save ($out | path join cargo.stderr)
if $built.exit_code != 0 { error make {msg: 'benchmark build failed'} }
let artifacts = ($built.stdout | lines | each {|line| $line | from json } | where {|x| $x.reason == 'compiler-artifact' and $x.target.name == 'shader_eng04_bench' and $x.executable? != null })
if ($artifacts | length) != 1 { error make {msg: 'expected one benchmark executable'} }
let binary = $artifacts.0.executable
let digest = (open --raw $binary | hash sha256)
let driver = (do { ^nu scripts/bench/shader_eng04.nu --source $root --revision $revision --binary $binary --sha256 $digest --output ($out | path join report.json) --raw-dir ($out | path join raw) --pairs 10 --batch 10 --samples 20 --timeout-seconds 180 --machine 'replace with CPU, OS, core count' --conditions 'replace with load, power, thermal state' } | complete)
$driver | to json | save ($out | path join driver.json)
if $driver.exit_code != 0 { error make {msg: 'driver failed; retain raw receipts'} }
```

This is a repeated CPU microbenchmark on one expression, not a GPU timestamp, MCU performance, UI frame latency, display deadline or representative application census. An idle host is preferred; if load is shared, report it and do not infer small wins. Compare raw distributions and review the exact binary and Cargo JSON, not only summaries. Bounded sampling-table reuse remains unimplemented unless a separate matched workload demonstrates cost and establishes its memory budget.

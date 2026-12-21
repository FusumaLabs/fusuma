# ENG-13: bitmap color font parity

**Status: implementation in progress; no Cargo compile, render, GPU, benchmark, or quality gate has run.** This note describes the proposed slice and outstanding checks, not a feature-complete claim.

## Findings and scope

Runtime text currently chooses COLR with `skrifa` in `crates/sumie/src/cpu/text.rs`; otherwise glyph outlines are rasterized. The resulting color masks are consumed by `cpu/mod.rs::blend_mask`, with an existing GPU atlas handoff. Bitmap strikes are not decoded by the existing path. `skrifa` 0.49 can expose CBDT/CBLC and sbix strike PNGs; existing optional `png` 0.18 uses `std`, so enabling it for the existing `text` feature would break that feature's `no_std` contract.

This isolated worktree proposes `bitmap-color = ["text", "png"]`, leaving the default and `text`-only graphs unchanged. It attempts existing COLR first, then PNG in sbix or CBDT/CBLC, then the existing outline fallback. The supported subset is PNG strikes only: sbix `dupe`, JPEG, TIFF, raw BGRA and monochrome bitmap strikes are not implemented. Source images and scaled output are bounded to 1024×1024 pixels and PNG compressed input to 8 MiB; malformed, mismatched and oversized images must take another supported strike or the outline fallback. Only the first 256 original strike indices per table are examined, including malformed entries, and up to 16 candidate strikes among that prefix are tried, ordered by exact/nearest larger then nearest smaller; later strikes fall back even if otherwise valid. The sbix/CBLC declared array extent is preflighted in `u64` before calling read-fonts' `usize`-based array access, preventing the dependency's trailing-addition overflow on 32-bit targets. These bounds cover strike index traversal and image decoding, not all font parsing or end-to-end rendering work. The requested `png::Limits { bytes: 8 MiB }` applies on a best-effort basis to decoder allocations; it is **not** a hard bound on the decoder's total memory. Text and iCCP metadata are ignored, and PNG signature/IHDR dimensions are checked before decoder construction. Color resampling is bilinear in premultiplied space, stored as straight RGB plus alpha for the existing CPU/GPU color-mask contract. The explicit Sumie-owned per-glyph buffers can peak at roughly 8 MiB while decoding (PNG output plus RGBA source) or 9 MiB while resampling (RGBA source plus alpha and four-byte colors), excluding allocator overhead and any decoder storage. Bitmap masks use a feature-only 8 MiB retained-payload budget, accounting `alpha.capacity()` and `colors.capacity() * size_of::<Color>()` with checked arithmetic; a glyph that cannot fit after a bounded clock pass is held only until the draw callback returns. The existing count-only cache policy for other masks is unchanged. This budget excludes allocator metadata, transient glyphs, PNG internal allocations and other glyph types, so it is not an aggregate process-memory guarantee. The proposed behavior is not yet verified against real fonts, adapters, or every edge case.

The existing GPU atlas (`gpu/mod.rs::ATLAS`, `gpu/atlas.rs`) has an at-most-8 MiB shared payload region, accepts a glyph only up to one quarter of that region and accounts at least four bytes per nonempty color mask. Thus at most 2,097,152 distinct nonempty bitmap allocations fit before atlas reset; pictures and other masks reduce that number. One `draw_text` checks room before lending the atlas, and failed `put` operations do not insert glyph-map entries; after it is nearly full, the next draw rotates it. The glyph map and staging vector retain allocator-dependent high-water capacities after rotation, so neither their actual host allocation nor driver memory is capped at exactly 8 MiB. Per-glyph staging for a kept bitmap creates another temporary vector with at most 2 MiB of initialized payload; its capacity can be greater. None of these are included in the CPU bitmap budget. Nonretained CPU bitmaps receive a new serial on every decode rather than a shared zero serial, so they cannot alias the GPU atlas before the existing `u64` serial wraps. The pre-existing glyph serial counter does not invalidate the atlas on wrap; that limitation remains open and is not solved or claimed here. These source-derived bounds and rotation behavior still need adapter tests.

## Source-only checks performed

- `cargo tree --locked --offline -p sumie --no-default-features --features text --target thumbv6m-none-eabi -e normal -i png`: no PNG dependency. The equivalent no-feature query also printed no dependencies.
- The same query with `--features bitmap-color --target wasm32-unknown-unknown` found existing `png 0.18.1` beneath Sumie. This is a dependency graph query, not a compilation or proof of wasm functionality.
- At the earlier checkpoint, the Python generator produced CBDT/sbix-only and COLR+bitmap hybrid fonts from Apache-2.0 `colr_1.ttf`. Its Nushell replacement `nu crates/sumie/tests/fonts/make_bitmap_fixtures.nu --output <directory>` was run twice; all five outputs were byte-identical to each other and to commit `cbe2a0b`. A wrong-source checksum was rejected before output. Synthetic fixtures are not representative real-world fonts.
- Inspected `png` 0.18.1 `decoder/mod.rs` and `decoder/stream.rs`: `Limits` is best effort, does not include caller buffers, and accounts for some but not every internal allocation. `read_info` can read ancillary metadata before returning; the proposal ignores text and iCCP, preflights the PNG header/dimensions before decoder creation, and rejects mismatched APNG subframe dimensions rather than assuming canvas size.
- Checked generated `fallback_sbix.ttf` table offsets/signatures independently in Python: its 16-ppem image has an invalid PNG signature and its 32-ppem image has a valid PNG signature. A source-only regression asks for 16 ppem and expects a valid later strike; it has not compiled or run.
- Rebased the isolated worktree onto `9549e2d`; the dispatch-only reverse patch `/tmp/sumie/bitmap-color-production.patch` was regenerated and checked against the new file.
- Added source-only tests for actual `Glyphs::place` serials when budget pressure forces two transient decodes, the 16-strike retry cutoff using in-memory test fonts, and a tiny GPU atlas with profiler-asserted rotations and CPU pixel comparison. Source inspection also shows `Embedded` starts with run-time text disabled, `png` alone does not activate bitmap drawing, text colour with zero alpha skips the draw, and transformed text lends its glyph cache/fallback fonts to the scratch renderer. Regression tests were added for PNG-only outline fallback, zero text alpha, and transformed bitmap fallback. These tests are not compiled or run; the GPU test's atlas occupancy assumptions require validation.
- Compared sbix metrics to cached `glifo 0.5.0`'s `calculate_bitmap_transform`: PostScript name `AppleColorEmoji` requires a compatibility outer offset `(0, size/8)` rather than normal font-unit bearings. The proposal mirrors that only for sbix; a source-only test renames our synthetic font in memory and checks the expected placement, as well as an identically renamed CBDT control. No Apple font was read. A separate reverse-apply-checked production switch is `/tmp/sumie/bitmap-color-apple-production.patch`; red-first execution and actual platform rendering remain pending.
- `rustfmt --edition 2024 --check` on the changed Rust files and `git diff --check`: passed at the checkpoint.

## Remaining acceptance and next step

1. Acquire the serialized build slot and sufficient disk headroom; do not build in parallel with another gate. In the owned worktree, use the saved `/tmp/sumie/bitmap-color-production.patch` to temporarily reverse **only** the production text dispatch, retain the feature and fixtures, run the focused integration regression expecting an actual red result, and immediately reapply the patch. Check the return code for the intended missing-color failure, not a build/fixture failure.
2. Compile and fix actual focused tests for the real generated CBDT/sbix fonts, decoded dimensions/channels/alpha, invalid and oversized inputs with outline fallback, bad-nearest/good-later strike selection, COLR priority, alpha, scaling, clipping, RGB565, capacity accounting and unretained fresh serials. Add a dual-table fixture proving malformed sbix recovers to CBDT (no such fixture exists yet), plus GPU transformed/uncached parity. Confirm the feature-only retained-payload cap and incremental-eviction limits with mutation tests before release. Verify both bitmap glyphs actually paint, not a vacuous white picture. Tests are currently source-only and may require correction.
3. Run GPU parity for both formats with required adapter, opaque and translucent backgrounds and cache/repaint paths; do not widen existing tolerances. Inspect a real multicolor render and independently check placement and baseline metrics. Confirm supported real-world font licensing without copying OS fonts into Git.
4. Check default/no-alloc, `text` no-std/alloc and wasm builds, `bitmap-color` with and without GPU, unchanged COLR/default pixels, clippy and required gates. Mutation-check changed lines; record caught, survived, unviable and timed-out cases separately. Benchmark matched warmed text fixtures with checksums and alternating AB/BA old/new; report median and p95 and machine contention, not frame latency claims.
5. Update this note, SUMIE/ROADMAP and the assessment tracker with reproducible commands/results in the same commit, rebase to current main, run exact-tree gates, and ask parent before push. Preserve 21-crate split and release hold.

## Proposed serialized warm-target commands (not run)

These are a preparation, not results. Execute only after the parent grants an exclusive CPU/build and GPU slot, approves an existing warm target directory, and confirms stable headroom. The isolated worktree remains `/tmp/sumie/wt-engine-bitmap-fonts`. Set `ENG13_WARM_TARGET` to that **approved absolute existing directory**; the main checkout's `/Users/EBEMXC4/Projects/fusuma-labs/fusuma/target` exists but is shared and is **not** authorized by this note. Do not remove or clean it. All builds are offline, at most two jobs, with no overlapping gates or benchmarks. Check free disk before each step and monitor during builds; stop before the 14 GiB floor, and only start at 16 GiB or higher (more is advisable because compilation can grow the target).

```bash
cd /tmp/sumie/wt-engine-bitmap-fonts
: "${ENG13_WARM_TARGET:?parent-approved absolute warm target required}"
test -d "$ENG13_WARM_TARGET"
export CARGO_TARGET_DIR="$ENG13_WARM_TARGET" CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=2
space() { test "$(df -Pk "$CARGO_TARGET_DIR" | awk 'NR==2 {print $4}')" -ge 16777216; }
space || { echo 'less than 16 GiB free; stop'; exit 1; }
git apply --reverse --check /tmp/sumie/bitmap-color-production.patch
# Return the production dispatch even if the red command errors or the shell is interrupted.
restore_eng13() { git apply /tmp/sumie/bitmap-color-production.patch; }
git apply --reverse /tmp/sumie/bitmap-color-production.patch
trap restore_eng13 EXIT
set +e
set -o pipefail
cargo test --locked --offline -p sumie --no-default-features --features bitmap-color \
  --test bitmap_color regression_cbdt_and_sbix_fallback_draw_the_embedded_colors \
  -- --exact --nocapture 2>&1 | tee /tmp/sumie/eng13-red.log
red=${PIPESTATUS[0]}
set -e
restore_eng13
trap - EXIT
# A compiler error, skipped test, or a different panic does NOT establish red.
test "$red" -ne 0
grep -F 'missing opaque red glyph pixel' /tmp/sumie/eng13-red.log
# Separate red-first check for the Apple sbix compatibility bearing, preserving the rest.
space
git apply --reverse --check /tmp/sumie/bitmap-color-apple-production.patch
restore_apple() { git apply /tmp/sumie/bitmap-color-apple-production.patch; }
git apply --reverse /tmp/sumie/bitmap-color-apple-production.patch
trap restore_apple EXIT
set +e
cargo test --locked --offline -p sumie --no-default-features --features bitmap-color \
  --lib regression_apple_sbix_uses_compatibility_bearings_but_cbdt_does_not \
  -- --nocapture 2>&1 | tee /tmp/sumie/eng13-apple-red.log
apple_red=${PIPESTATUS[0]}
set -e
restore_apple
trap - EXIT
test "$apple_red" -ne 0
grep -F 'regression_apple_sbix_uses_compatibility_bearings_but_cbdt_does_not' /tmp/sumie/eng13-apple-red.log
grep -F 'assertion `left == right` failed' /tmp/sumie/eng13-apple-red.log
space
cargo test --locked --offline -p sumie --no-default-features --features bitmap-color --test bitmap_color
space
cargo test --locked --offline -p sumie --no-default-features --features bitmap-color --lib cpu::text::
space
SUMIE_GPU_REQUIRED=1 cargo test --locked --offline -p sumie --no-default-features \
  --features bitmap-color,gpu-profile --test bitmap_color -- --nocapture
space
cargo test --locked --offline -p sumie --no-default-features --lib
space
cargo test --locked --offline -p sumie --no-default-features --features text,png --lib regression_png_alone_does_not_enable_bitmap_glyphs
space
cargo check --locked --offline -p sumie --no-default-features --features text --target thumbv6m-none-eabi
space
cargo check --locked --offline -p sumie --no-default-features --features bitmap-color --target wasm32-unknown-unknown
```

This focused sequence does not replace mutations, real-font/visual verification, allocation and performance measurements, clippy, design/quality gates, release workspace tests, or exact-tree reruns. If the red run does not compile, fix the actual cause and repeat it; do not report a test failure caused by the compiler as a red regression. Inspect GPU trace and both actual rendered and CPU pixels; a skip without a required adapter is not acceptance.

## Independent quality-audit failure triage (source only)

The audit's primary-checkout `docs/plans/quality/README.md:82` reports 4/7 CPU and 6/9 GPU bitmap integration tests passed; the failures are the direct RGBA red/blue/green assertions, RGB565 red/blue assertions, and transformed RGBA red/blue assertions. It says the first RGBA panic was “missing opaque red glyph pixel,” but does not state which font or provide a raw output log. The tests iterate CBDT first, so that panic prevents the sbix case from running in that test; the same ordering applies to the other two tests. The original assertions remain unchanged. CPU/GPU agreement does not prove that the correct bitmap was selected.

A **test-oracle hypothesis**, not a verified runtime result: the generated CBDT strike is only 2×2, with opaque red at top left, half-alpha green at top right, transparent blue at bottom left and opaque blue at bottom right. Runtime line height 32 requests `32 × 100 / 121 = 26.44628` ppem, so the 16-ppem image scales by about 1.652893. `bitmap::paint` samples bilinearly in premultiplied space with transparent pixels outside the source. Assuming the first glyph's x phase is zero, the CBDT bearings (0, 2) put its four-by-four sampled mask at `(0, -4)`. Independent arithmetic from the fixture and the source sampling formula predicts, on white, approximately `(255,53,53)` for its strongest red-only pixel and `(53,53,255)` for its strongest blue-only pixel. Neither satisfies the integration assertion's `<30` in the other channels, despite being strongly coloured. The frame's RGB565 quantization cannot plausibly turn ~53 into <30; the transform adds another sampling step, making its `<70` assumption similarly questionable. Exact output may differ by rounding, the actual shaped run/phase or an unexpected fallback; **do not infer a production fix or relax the assertions from this calculation alone**. The bitmap unit test separately demands all four decoded source pixels exactly, so the true opaque PNG source remains a strong, independently testable contract.

Two explicitly ignored, source-only diagnostics now preserve the existing regressions and expose every stage for **both** fonts without aborting at the first colour assertion:

```bash
# Run only after an exclusive build slot, an approved warm target and safe free space.
cd /tmp/sumie/wt-engine-bitmap-fonts
export CARGO_TARGET_DIR="$ENG13_WARM_TARGET" CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=2
cargo test --locked --offline -p sumie --no-default-features --features bitmap-color \
  --lib diagnose_bitmap_audit_layout_decode_and_masks -- --ignored --nocapture
cargo test --locked --offline -p sumie --no-default-features --features bitmap-color \
  --test bitmap_color diagnose_bitmap_audit_pixels_by_font_and_target -- --ignored --nocapture
cargo test --locked --offline -p sumie --no-default-features --features bitmap-color \
  --lib regression_fixture_strike_png_dimensions_alpha_and_channels_are_exact -- --nocapture
cargo test --locked --offline -p sumie --no-default-features --features bitmap-color \
  --test bitmap_color -- --nocapture
```

First diagnostic reports chosen font, glyph ID, shaped ppem/phase, selected strike, PNG channels, bearings and produced mask. Second prints all non-white final pixels separately for CBDT/sbix and RGBA8/RGB565/transformed RGBA8. Compare row/column coordinates and colours to an independently computed bilinear/premultiplied oracle and to the direct raw source. If font ID/data or PNG decode differs, investigate fixture/fallback; if mask differs, investigate placement/raster; if only final pixels differ, investigate blending/stride/transform. Once reproduced, use an independently calculated pixel oracle (including both formats, 565 quantization and transform) rather than simply lowering thresholds, then rerun the original red/green dispatch checks and required-adapter suite. An alternative test-fixture fix is to add sufficiently large uniform colour regions so the existing opaque-pixel expectations are meaningful, retaining separate exact tests for the original 2×2 interpolation/alpha source. Neither approach is a verified fix yet; tests, fixtures, baselines, tolerances and production rendering remain unchanged by this triage.

### Isolated remote experiment

At this checkpoint the locally cached `origin/main` is `9638f855b75f09320fd9c8208ebb625d967a2b66`; no files changed by this experiment overlap the intervening main diff from `9549e2d`. A binary-complete patch can be applied to that exact base in a **separate, unmerged experimental branch**. The added `.github/workflows/eng13-bitmap-diagnostics.yml` runs only on a matching pull request (or dispatch after the workflow exists on the default branch); it emits both ignored diagnostics before running the original unchanged CPU and required-lavapipe GPU tests. GitHub-hosted CI installs its own dependencies; no local downloads occurred. It grants only `contents: read` and performs no publishing. Existing all-features quality CI is also expected to run and may fail: the bitmap assertions are already known red in the independent audit. Do not merge this diagnostic branch or treat a green unrelated check as ENG-13 acceptance. The workflow has only passed static `actionlint`; it has not run on GitHub.

### Remote diagnosis and proposed separate block fixture

The collected remote diagnostic run `50780629827` confirmed the actual shape and mask, not just the arithmetic hypothesis: both selected their expected fallback font and glyph 8, shaped ppem 26.446281, decoded all four original PNG texels exactly, and produced coloured masks. On white, the 2×2 CBDT strike produced red `(255,53,53)` and blue `(53,53,255)`; RGB565 gave approximately `(255,52,49)` and `(49,52,255)`. sbix also produced both colours but no pixel met the original `<30` other-channel threshold. Transform sampling further softened those isolated texels. The remote direct-decode test and 36 text unit tests passed; the original integration suite remained red (4 passed, 3 failed), while required-lavapipe GPU parity and atlas-rotation tests passed. This evidence identifies the observed assertion/fixture mismatch, but does not establish real-font metric correctness, all renderer paths, or release readiness.

The proposed correction retains the original 2×2 fonts and their exact decoded RGBA assertions, adds explicit alpha/colour checks at the observed shaped ppem (one-channel rounding tolerance of 1), and adds separate 8×8 integration fonts with 4×4 red/half-green/transparent-blue/opaque-blue regions. An independent arithmetic reference, `nu crates/sumie/tests/fonts/reference_bitmap_sampling.nu`, reproduces the complete 2×2 coverage/color masks for the observed baseline and phase; its results match the remote diagnostic and the new assertions. The three end-to-end opaque-colour tests select the large-block fonts without relaxing their original `<30`/`<70` thresholds; the original small fonts remain in CPU/GPU parity and other coverage, plus a new one-channel-tolerance-1 end-to-end check of the calculated red/blue samples on white. Direct decoding checks all 64 block texels. The Nushell generator preserves all five pre-existing font files byte-for-byte; two invocations produced byte-identical new files (`blocks_cbdt.ttf` SHA-256 `cf570fb48efa51ca9a79da0bb97626f05beabc4d9ea8285ddf264ee5fd6858ed`, `blocks_sbix.ttf` SHA-256 `91909bbfa1cea2b365fb779ab4a08277bba1317476b76a7bda72b85610590cb6`). These changes are **not yet compiled, rendered or run in CI**. Rerun the same remote diagnostics and full CPU/required-GPU regressions, then repeat dispatch-red and verify real fonts; do not treat the synthetic fixture fix as a production parity sign-off.

### Executable 32-bit bitmap guard and CPU parity gate

`nu scripts/ci/bitmap_32bit.nu` is an independent, offline gate for an already provisioned `i686-unknown-linux-gnu` Rust target, 32-bit linker/runtime and locked Cargo dependencies. It forces overflow checks on all compiled crates and caps Cargo at two build jobs; it **does not install or download** the toolchain, system libraries, or dependencies. It requires each of seven exact tests to execute once and pass, so a cross-compile, missing binary, wrong filter, ignored test or zero-test result cannot count as success. The gate sets `CARGO_ENCODED_RUSTFLAGS` to `-Coverflow-checks=yes`, overriding a caller's Rust flags; configure any cross-linker with Cargo's target linker configuration instead.

The first, explicitly ignored sentinel refuses a non-32-bit process, actively verifies overflow checks, and tests valid and malformed synthetic `sbix` and `CBDT/CBLC` tables separately through production bitmap selection and decoding. The six other tests check exact decoded source texels, independently derived two-by-two mask and compositing samples, clipped repaint, transformed text, and RGB565. Each existing test covers both formats. These are CPU checks on **synthetic fixture fonts**, not a real-font or Apple emoji metrics test; they exercise neither the native GPU atlas nor GPU texture/compositing stages.

To validate the guard rather than just a passing fallback, on a prepared isolated runner execute the same gate on the unchanged tree, then separately mutate away the `sbix` and `CBLC` extent guard and require each mutant's sentinel to fail from the dependency's checked 32-bit addition; restore the tree and rerun green. Record the runner/architecture, Rust toolchain, target, linker, exact per-test receipts, and each red/green result. No such 32-bit execution or mutant result is claimed here. An optional manual-only CI workflow invokes this gate through the mutation driver on a pre-provisioned runner; its presence alone is not report closure.

#### Runner preflight and isolated guard mutations

On a pre-provisioned Linux runner, invoke `nu scripts/ci/bitmap_32bit_mutation.nu /absolute/existing/scratch-root` from the **committed** candidate tree. It requires at least 16 GiB free, a preinstalled i686 target, and a working executable 32-bit linker/runtime. It compiles, links and runs a tiny overflow-checked 32-bit probe before Cargo. It does not install or download anything; target dependencies must already be in the local Cargo cache.

The script resolves the scratch root and rejects any location inside the invoking worktree. It creates a new unique directory, retains it and all build artifacts, and archives `HEAD` there; uncommitted changes are deliberately excluded. In that copy it runs the full seven-test gate, separately bypasses the sbix and CBDT extent guards, and requires each red test to report the named sentinel, checked addition overflow, and the corresponding `read-fonts-0.46.0` generated source file. Each original source is restored before the result is evaluated, followed by an exact-one-test green; it then runs the full gate again. The error match is intentionally tied to the locked dependency version; re-review it when that version changes. An interrupted process can leave its **scratch copy** mutated, so inspect it before reuse; no owner worktree is edited or cleaned.

This path and its fake-command orchestration have been tested, but the current ARM64 host has no executable i686 target and insufficient free space; no real 32-bit build, probe or mutant result is claimed. It has not been dispatched on an approved prepared runner. It does not cover real-font metrics or GPU execution.

#### Bounded local real-font inventory (no redistributable bitmap fixture selected)

A read-only SFNT/TTC directory scan at base `24ebd23` examined platform fonts under `/System/Library/Fonts` and `/Library/Fonts`, cached Cargo registry fonts (45 font files), and the current checkout's font assets. The installed Apple Color Emoji collection contains two `sbix` faces and is 192,123,488 bytes; no explicit redistribution rights for it were established, so it was neither copied nor subset. Cached `NotoEmoji-Regular.ttf` has no `sbix`, `CBDT` or `CBLC` table, and `GpuiTestColor.ttf` has `COLR`, not bitmap strikes. Several system fonts have `EBDT`/`EBLC`, not supported colour `CBDT`/`CBLC` strikes. The existing committed CBDT/sbix test fixtures are synthetic, not real-font evidence. This inventory covers only those roots and is not an exhaustive search of all caches. A licensed, bounded real bitmap font and an independent metrics/pixel oracle remain necessary before real-font fidelity can be claimed.

#### Manual GitHub and Gitea i686 deployment

Both hosts have `bitmap-i686.yml`, triggered **only** by `workflow_dispatch`. These workflows do not run on push, pull requests, merge queues or schedules, and are not release gates by themselves. GitHub must have the workflow on its default branch before it can be manually dispatched; select a trusted, committed ref containing the gate. Confirm manual dispatch support and ref selection on the actual Gitea/Forgejo version before relying on its mirror. The workflows use checkout with cleanup and persisted credentials disabled; checkout still needs access to the repository. Give the runner a dedicated checkout workspace: checkout still switches the tracked files to the requested ref, and untracked files are not cleaned. The mutation driver tests an archive of committed `HEAD`, not untracked workspace files. No step installs toolchains or downloads Cargo dependencies, and the gate itself sets Cargo offline and uses `--locked`.

The job requests the custom label `fusuma-i686-offline` (on Gitea/Forgejo map that exact label to a dedicated **host**, not a fresh container). Assign the label only to a trusted, exclusive Linux runner provisioned in advance with:

- a runner version capable of executing the respective checkout action (`actions/checkout@v7` on GitHub, `@v4` on Gitea), plus Nushell 0.116.1, Git, GNU `tar`, `realpath`, `mktemp`, `df`, util-linux `flock`, and a configured Rust/Cargo toolchain at least the workspace MSRV;
- preinstalled `i686-unknown-linux-gnu` Rust standard library, a working i686 linker and libraries, and an OS/kernel capable of actually executing the resulting 32-bit process;
- the locked Cargo registry/git source dependencies already in its local cache, including `read-fonts` 0.46.0, with no network fallback;
- an existing writable `/var/tmp/fusuma-eng13` directory outside the checkout, on a filesystem with at least 16 GiB free before starting and enough additional capacity for the full build while maintaining the owner's disk floor.

`bitmap_32bit_locked.nu` takes a nonblocking exclusive lock at `/var/tmp/fusuma-eng13/bitmap-i686.lock`, shared by these two workflows only if both hosts use that **same filesystem and lock path**. A missing lock utility or contention fails; the lock does not coordinate unrelated builds, so the owner must still schedule an exclusive build slot. The mutation script retains its uniquely named scratch and target directory for audit and does not clean it. If interrupted during a mutant, only that retained scratch copy may remain modified; never reuse it without inspection. A later cleanup requires separate owner authorization.

These mirrored workflows and their dispatch paths have only been statically checked; no matching runner or genuine 32-bit CI execution has been demonstrated. A dispatch left queued for lack of a matching runner is not a pass. Before considering the i686 evidence complete, capture actual baseline/final seven-test receipts and both format-specific guard-mutant reds from the prepared runner. This remains synthetic-font CPU evidence, separate from real-font fidelity and GPU-native stages.

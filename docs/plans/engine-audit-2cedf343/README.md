# Fusuma vs Vello and Taffy — follow-up at 2cedf343

**Decision:** prioritize accurate flex edges, then recover patterned List performance and column wrapping cost. Do not replace either engine on this evidence. A faster non-equivalent rendering or layout is not a win.

Snapshot `2cedf343bad49578f5ff28f824dfe8cf48ad0b01` (local origin/main, not the older dirty checkout). Compare [Astra](../ASTRA-ENGINE-GAPS.md) and [historical measurements](../ENGINE-COMPARISON.md). CodeGraph indexed this detached tree (675 files, 22,356 nodes, 141,199 edges); followed column_flow_size, place_column_flow, column_wrap, invalidate_percent_height_columns and hatch. Verified lines directly, including integration tests and external calls not resolved by the graph. All paths relative to this revision. Apple M4 Pro, Darwin arm64, rustc 1.100.0, release, shared machine with competing builds. Exploratory single-process measurements, **not qualification**. No GPU, browser, MCU or energy measurements.

## 1. Sumie vs vello_cpu 0.4.0: pattern cost, not a consistent tail loss

Cyberdeck List, 327 nodes, 500 balanced rounds per theme, 1,000 samples per cell. µs p50 / p95 / p99, rounded. [Raw log](list.log.gz). Full invalidation outside timer; frame through pixel read, not presentation. Both themes changed 24,476 Sumie pixels on toggle. Before/after RGB mean error <0.133, flat maximum ≤1, geometry and same-engine repeat gates passed (cyberdeck_list_profile.rs:38–79,302–466). This is not bit equality across engines.

| Theme | Patterns | Sumie | Vello | Sumie faster rounds |
|---|---|---:|---:|---:|
| Dark | on | 615 / 688 / 713 | 610 / 778 / 824 | 256/500 |
| Light | on | 614 / 681 / 715 | 599 / 762 / 808 | 234/500 |
| Dark | off | 336 / 401 / 415 | 505 / 676 / 718 | 500/500 |
| Light | off | 335 / 396 / 413 | 502 / 658 / 708 | 500/500 |

Subtract each engine's off median from its on median: ~279 µs Sumie vs 105/98 µs Vello. Astra's 284 vs 95 µs penalty broadly repeats; **its p99 loss does not**. Median of within-round differences (mean of each engine's two observations, Sumie minus Vello) is −1.5/+5.9 µs on, −173.9/−173.2 off. On, successive 100-round block medians change sign in both themes. Do not equate marginal percentiles with paired differences or independent runs.

**Target:** to lead Vello's patterned median by 10% at these baselines, save ~67 µs dark and ~75 µs light without removing decor. In crates/fusuma-ui/src/decor.rs:221ff hatch clips and batches eight disjoint segments per path to fit fixed storage. First count actual calls, emitted segments, fallbacks and covered pixels; distinguish that helper from Fx presets. Compare current implementation with a bounded reusable diagonal coverage tile keyed by step, stroke, device phase and transform, applying color and clip at composition. Fall back on unsupported transforms or memory pressure. Test translations by one pixel, clipped ends, alpha overlap, partial damage and RGB565; require identical candidate vs baseline pixels before timing. Preference toggle alone does not identify a hot function. Keep off-path cost and retained memory visible.

## 2. Fusuma Tree + Tsubo vs Taffy 0.15.1

[Five benchmark tests passed](layout.txt). Batch means, µs; ratios from harness. These include mutation APIs, not isolated solver time.

| Workload | Fusuma | Taffy | Taffy / Fusuma |
|---|---:|---:|---:|
| 902-node dashboard resize | 47.2 | 109.3 | 2.3× |
| Cell fits | 1.5 | 22.4 | 14.5× |
| Cell grows | 3.4 | 30.7 | 9.1× |
| 600 wrapped | 32.7 | 48.6 | 1.5× |
| 60 deep, leaf | 10.9 | 141.4 | 12.9× |

One resize allocation count: 0 vs 1,551. Not construction or peak bytes. crates/fusuma-ui/tests/taffy_bench.rs:200–315 checks initial last-card height/y, not every mutated edge. Taffy clones/replaces style; Fusuma changes bounds on resize. Benchmark both public update cost and separately instrumented solver work. Add full edge comparisons outside timing at both widths and after each distinct mutation. No tail claim from batch means.

**Internal loss:** same file:631–705, 600 fixed children transposed, main extent 608↔808. Four repeat row/column µs pairs (column first on odd runs): 25.624/52.838, 26.382/53.576, 26.305/53.620, 26.191/53.206. ~2.04× column cost, **not Taffy**. Fixture checks every transposed rectangle at 808 only; add 608 and return trip.

CodeGraph → crates/fusuma-ui/src/layout.rs:1148–1166 measures through ColumnCells; :1206–1241 computes columns, shifts and iterates slots, then resolves the cell again. crates/tsubo/src/wrap.rs:308–345,1963 enables fractional eligibility for definite start-aligned columns even on this fixed fixture. Count cell reads, line walks and actual fractional results; avoid attributing cost to wrapper construction without profiling. Trial reusing resolved cell data within one placement step, then bypass fractional work only when proven integral. Preserve percentage-chain invalidation (:1082), reverse, bounds and fractional fills. First target ≤1.5× row with no row slowdown or extra per-node storage.

## 3. Promotion criteria

1. Lock geometry and pixels first. Distinguish documented policy from defects. Add the probes below before widening oracle tolerances. Keep fixed-storage and alloc paths, nested and retained edits in scope.
2. Run at least four independent balanced process pairs on idle hardware, retain raw observations, rotate engine order, report each run and paired differences. For a workload lead require ≥10% lower median in each pair and no p95/p99 regression, with startup, allocations, peak bytes and cache eviction reported. Increase samples if tail rankings move. Proposed thresholds, not existing project policy.
3. For GPU repeat on physical adapters with matching formats, residency and copy boundary; separate submit, completion and presentation. For end-user benefit test scrolling List with sparse text changes, resize and full damage against full redraw; report input-to-present and missed frame budget. Do not add layout and raster numbers from different fixtures.

## Reproduce in clean disposable checkout at snapshot

```sh
cargo test --locked --offline --release -p fusuma-ui --features box-model --test taffy_bench -- --ignored --nocapture --test-threads=1
# Repeat column_wrap_against_transposed_row with BENCH_COLUMN_FIRST=1 and unset.
FUSUMA_LIST_REV=$(git rev-parse HEAD) FUSUMA_LIST_HOST="M4 Pro shared $(rustc -V)" FUSUMA_LIST_SAMPLES=500 \
  cargo test --release --locked --offline -p vello-oracle --test cyberdeck_list_profile cyberdeck_list_pattern_preference_paired -- --exact --ignored --nocapture --test-threads=1
cp docs/plans/engine-audit-2cedf343/gap_probe.rs crates/fusuma-ui/tests/
cargo test --locked --offline --release -p fusuma-ui --features box-model --test gap_probe -- --nocapture
```

Probe prints parent width, then x/width/height on each side; inspect [output](geometry.txt), not exit status. No equality assertion. The 160 and 168 cases are fresh trees.

## Tsubo vs Taffy: two single-line flex probes

Fusuma `2cedf343`; [Taffy 0.15.1, pinned flexbox source](https://github.com/DioxusLabs/taffy/blob/0064bd54cbe38bf1d8bcd6ec6ab0704d45fb048a/src/compute/flexbox.rs). Both primary cases reproduced in the toolkit walk (see `gap_probe.rs` and `geometry.txt`); resize sequences, extra controls, generic walk and browser checks below are proposed. Neither probe involves grid, wrapping or percentage heights (`docs/plans/ASTRA-ENGINE-GAPS.md:50–77,173–188`). Use zero padding, margins, gaps and minima, no maximum, and no shrinking. Compare every edge in both walks, fixed and alloc, against Taffy and Chromium within 1 CSS px.

### 1. Equal fills can move an interior edge by 4 px

`crates/tsubo/src/flex.rs:712–722,791–794` floors each share and passes the remainder to later siblings. [Taffy:1871–1877](https://github.com/DioxusLabs/taffy/blob/0064bd54cbe38bf1d8bcd6ec6ab0704d45fb048a/src/compute/flexbox.rs#L1871-L1877) computes each target from the same floating-point free space. The randomized oracle generates at most six children and tolerates 2 px (`crates/fusuma-ui/tests/flex_oracle.rs:80,519–525`). Checking only total width misses this entirely.

**Test:** 168 px row, sixteen empty `Fill(1)` children, basis zero. Observed Tsubo widths eight 10s then eight 11s: child nine starts at 80 instead of 84 (8 × 10.5). Resize 168→160→168; the 160 control should agree exactly. Test cumulative weighted edges rather than successive truncation; require the last edge to remain 168.

### 2. Explicit stretch loses to aspect ratio

`crates/tsubo/src/tree.rs:3078–3093` marks content cross sizes stretchable and forwards the ratio. `crates/tsubo/src/flex.rs:742–749` deliberately resolves ratio before stretch. Taffy checks the **specified** auto cross size and non-auto margins [at 138–143](https://github.com/DioxusLabs/taffy/blob/0064bd54cbe38bf1d8bcd6ec6ab0704d45fb048a/src/compute/flexbox.rs#L138-L143), then uses the line cross size [at 2236–2261](https://github.com/DioxusLabs/taffy/blob/0064bd54cbe38bf1d8bcd6ec6ab0704d45fb048a/src/compute/flexbox.rs#L2236-L2261).

**Test:** 120 × 100 row; empty non-replaced child, width 40, content/auto height, 1:1 ratio, explicit `align-self: stretch`. Observed 40 × 40 vs 40 × 100. Toggle start→stretch→start; both start controls should be square. Repeat with a 70 px maximum height (stretch target 70). Treat this as a compatibility choice: qualify CSS behavior separately before changing the documented-in-code ratio precedence.

## Sumie vs the Vello adapter: two missing controls

Detached `2cedf343`; source inspection only. Paths below start at `crates/`. These extend `docs/plans/ASTRA-ENGINE-GAPS.md:260–310,330–343`: neither matched presentation copies nor gallery parity establishes equivalent image residency or gradient semantics. Findings concern Fusuma’s adapter, not limitations of upstream Vello.

### 1. Separate image residency from sampling cost

`Image::keep` permits caching immutable pixels (`fusuma-render/src/image.rs:115–129`). Sumie GPU can reuse an eligible atlas entry by ID and dimensions, **but still rebuilds and stages both sampling axes on every draw** (`sumie/src/gpu/mod.rs:2614–2668,2695–2716`). Even its warm bicubic test allows eight words per visible column and row (`sumie/tests/gpu.rs:1536–1553`). In contrast, ordinary Vello adapter draws clone the RGBA buffer into a pixmap (`vello-oracle/src/common/mod.rs:1202–1233`); the GPU adapter creates, writes and binds a fresh texture (`vello-oracle/src/gpu.rs:805–838`). A warm static-image win could measure upload policy rather than filtering.

**Test:** Scale one immutable 64×64 RGBA icon to 128×128 at 32 translated positions, bilinear, unclipped. Compare unnamed, fixed-ID and already-resident texture arms. Separately count texture creates, uploaded pixel bytes and staged axis bytes after warmup. Predict 32 adapter texture creates per ordinary frame versus no Sumie pixel reupload on atlas hits, yet 32 × 2 × (128+128) × 4 = 65,536 Sumie axis bytes. Test sharing identical axis tables within a batch; vary scale and clip as invalidation controls. Reject if pixels change, staged bytes do not fall, or completed-frame tails regress. Report resident and ordinary results separately.

### 2. Sweep gradients can silently become radial references

The contract permits radial fallback; `Gradient::sweep` normalizes degrees modulo 360 (`fusuma-render/src/effects.rs:32–34,105–114`). Sumie CPU subtracts the requested start fraction and wraps angular position (`sumie/src/cpu/mod.rs:126,148–154`). The adapter emits a sweep only for `Sweep(90)` and a radial gradient for every other start (`vello-oracle/src/common/mod.rs:934–951`). Thus an allowed fallback can invalidate both pixel and timing comparisons.

**Test:** Draw opaque black-to-white sweeps at 0°, 37°, 90° and 450° in an odd-sized square. Probe four equal-radius cardinal pixel centers, excluding the seam. At 0°, east and west should differ by about 128 gray levels (allow ±3); radial output predicts equal values. Require 90° and 450° to match in each backend. Validate arbitrary starts independently using clockwise `atan2(dx, -dy)` minus start, modulo one turn. Label radial cases as fallback, not Sumie failures or comparable sweep timings.

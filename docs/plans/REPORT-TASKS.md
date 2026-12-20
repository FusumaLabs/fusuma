# Outside review: implementation and release checklist

Sources: [Engine comparison](ENGINE-COMPARISON.md) and [Dependency audit](DEPENDENCY-AUDIT.md). This is the task tracker; [BRIEFS.md](BRIEFS.md) has worker scopes and gates. Use the IDs below in handoffs: the reports and earlier worker batches reuse some `E` numbers for different work.

An unchecked task is open even if a worker has started it. Close it in the same commit as the evidence, with the test or benchmark command and the remaining limits. A disproven finding can close with a reproducible negative result; an unavailable device is **blocked**, not passed. Feature prototypes close with measured keep/reject decisions, not promises to ship them.

## Local source cross-check

Checked local `main` at `2c592c8` with CodeGraph and native source/commit inspection. Call paths identify implementation seams, not passing runtime tests. Recheck the latest worktree before starting each task.

- Renderer: `Gpu::path_mask → put_cut → put_drawn`; `Gpu::flush` and `atlas_room` are separate upload/eviction seams. `TextShader::parse` is in `fusuma-render`, and its indexed application-side use is the Sumie speed benchmark, not a production per-frame parse site. S-B corrects the benchmark; don't add a renderer-wide parse cache for an unobserved problem. Both W9 `KNOWN` fixtures still exist.
- Layout: packed `tsubo::Track(u16)` already backs `grid_tracks` from reactive UI through the widget tree. `Cells` feeds both walks and holds one measured size; distinct intrinsic contributions are not already wired. Extend shared rules rather than reimplementing grid, and keep `Nodes::dense_index` as the caller-owned path.
- Product: `Tree::virtual_list` already pools fixed-height rows; prototype variable-height anchoring against that baseline. Embedded e-paper already has refresh and sleep logic with bus tests; AUD-07 is panel qualification, not a new driver.

## Already verified

- [x] **AUD-01 · D1:** Validate release order including versioned dev edges, publish eligibility, and error classification (`8c8f34a`). Embedded stays outside `PUBLISH`.
- [x] **AUD-02 · D2:** Check transitive layer dependencies and six isolated feature trees (`8c8f34a`, `cbada74`). This closes the report package, not all of C4.
- [x] **AUD-03 · D3 core:** Fix RAF recovery, duplicate start and retired canvas handling (`15914b8`). See `AUD-04` for the separate browser follow-up.
- [x] **ENG-01 · Correctness items 1–3:** Widen GPU diff arithmetic, account for path cache bytes, preserve dense rows beyond `u16` (`8f1b0b2`, `d8b7f04`, `bf278a4`).
- [x] **ENG-02 · CPU comparison:** Correct Vello's lazy-frame timing; the reported Cyberdeck slowdown did not reproduce (`3b08919`).
- [x] **LAY-01 · T-A indexed walk:** Benchmark and ship ordered/indexed dense walks; keep caller scratch and source/focus order (`206cf66`).
- [x] **LAY-02 · Precise sizing slice:** Fractional percentages in both walks, exact oracle fixture, Node still 224 bytes (`641a571`).

## Engine — one renderer worker at a time

- [ ] **ENG-03 · S-A / R1:** Record frame-tail traces: submits, upload bytes, fallback pixels by reason, cache misses and scratch peaks. Attribute dark Data and Cyberdeck page costs against matching controls before choosing optimizations. **Partial:** paired CPU/GPU gallery traces and opt-in frame counters isolate CPU List hatch painting (the dotted routine is not called in the measured frames) and trace repeated Cyberdeck scroll/chart clip masks. Matched-copy GPU timings and a synthetic same-pixel clip-lifecycle control support further reuse investigation, but exact GPU attribution, fallback pixels by reason, CPU glyph misses, edges and total scratch remain open. See [ENGINE-COMPARISON](ENGINE-COMPARISON.md#s-a--r1--first-frame-boundary-trace-partial).
- [ ] **ENG-04 · S-B:** Separate shader parse and execution timing; verify row evaluation and radial thresholds against scalar pixels in both formats. Publish paired timings and full gates. Prototype bounded sampling-table reuse only for measured repeated-scale cost.
- [ ] **ENG-05 · S-C:** Measure CPU glyph-cache, GPU atlas and path eviction cliffs at 0.9×/1.1×/2× capacity; land bounded eviction only where p99, hit rate and bytes justify it. Check stale generations and device loss.
- [ ] **ENG-06 · S-D / S6:** Static panels plus moving caret; compare against current damage path. **Partial:** bounded exact root-clip coverage reuse avoids redundant mask writes on the measured static gallery scenes, with changing-clip, nested-mask, resize and device-replacement checks; this does not retain nodes or skip draws. Show retained-node upload savings without stale pixels, extra idle frames or readbacks; test clipping, painter order and backdrop invalidation. Depends on ENG-03.
- [ ] **ENG-07 · S-E / R2:** Profile dynamic vector workloads, then test revision-keyed paths or another targeted change if justified. Preserve slice API and tiny-shape path. Publish actual Vello comparison, including losses. Depends on ENG-03.
- [ ] **ENG-08 · E1 follow-up:** Add localized max/count and alpha-sensitive fixtures. Report missing GPU adapters as skipped, or fail explicitly on the designated GPU runner.
- [ ] **ENG-09 · D5/W9:** Independently derive stroke-overlap and premultiplied rounding reference pixels; test full/partial repaint, CPU/GPU and text/bitmap. **Partial:** the 1/16-pixel premultiplied rounding pin has independently calculated 1D/2D and alpha references, full/strip and changed-damage checks, plus bitmap/runtime-text and Metal parity. Legacy intermediate quantization intentionally remains and can differ by one from a single final rounding; the `KNOWN` and stroke overlap remain open. See [SUMIE](SUMIE.md#d5--w9--premultiplied-transform-rounding-pin-partial).
- [ ] **ENG-10 · Correctness item 4 / R4–R5:** Test scratch-dependent transforms at 4095/4096/4097, including far-edge visibility and filter seams. Fix or specify deep-clip fallback rounding over translucent backgrounds.
- [ ] **ENG-11 · D5/W3 / R3:** Unequal corner shadows: damage bounds, CPU, then GPU. Asymmetric, zero, animated and clipped cases; uniform-corner reference pixels unchanged. After ENG-09.
- [ ] **ENG-12 · D5/W7 / R4:** Measure TextShader fallback; verify the compatible WGSL subset executes on GPU with CPU reference parity and separate cold compile timing. Unsupported expressions still fall back. After ENG-04 and ENG-11.
- [ ] **ENG-13 · S-F / R5:** Verify CBDT/sbix alongside COLR. Evaluate retained transformed layers and opt-in Kawase, glow and animated borders separately; no default pixel changes.
- [ ] **ENG-14 · Other experiments:** Record go/no-go for nine-slice shadow masks, parallel dirty tiles and early no-alloc edge clipping against the 160-edge limit. Include halos, winding/dash phase and atomic `TooComplex` behavior. E-paper transfer/refresh evidence belongs to AUD-07.

## Layout — both walks, one shared sizing rule

- [ ] **LAY-03 · T-A remainder / L6:** The scratchless reading-order test pins exact sibling visits at batch boundaries and at 1,600/3,200/6,400 reverse-ordered children; an independent brute-force first-fit reference checks persistent holes and multi-row spans. Packing row-probe counters, timings and scratch-byte evidence remain open; the fallback remains quadratic and is not an allocation-free asymptotic fix.
- [ ] **LAY-04 · D4/W4–W5 / L5:** Thirteen named Taffy cases classify both walks, 15/16/17-column boundaries, dense/index/row-scratch fallbacks, fractional percentages and wrapped row/column grow/shrink. Six exact flex fixtures record matched-geometry setup, first-layout and retained-edit samples plus scoped allocation counts for all three engines in versioned `lay04-bench.json`; counts and caveats are in `TSUBO.md`. Not T0/T1 complete: add grid and broader full-construction/allocation workloads, the whole-suite `bench.json`, and an external browser fixture manifest/runner before claiming coverage or widening capacity.
- [ ] **LAY-05 · D4/A11b:** The first eight `Kids::fill` timeouts were rerun as 24 isolated one-test cases: 7 mutations caught, 1 still timeout (not a kill); the remaining 24 tsubo and 11 toolkit cases were not rerun. IDs, historical/current coordinates, per-test results and reproduction commands are in `LAY-05-TIMEOUTS.md`; 36 remain unresolved.
- [ ] **LAY-06 · Correctness item 5 / L6:** Test deep wrap/percent/ratio settling against an extra full pass; either reproduce and specify deterministic fallback or record a negative result. Specify scratch large → short → large cell observability.
- [ ] **LAY-07 · CSS priority 1 / L1:** Logical edges, RTL and four insets through rows, grids and overlays. Verify mixed Arabic/Hebrew/LTR contents without changing source focus order.
- [ ] **LAY-08 · CSS priority 2 / L2:** Opt-in CSS sizing defaults, definite/indefinite values, intrinsic sizes, `fit-content`, box sizing and bounded clamp. Keep legacy wrap/percent behavior. LAY-02 already covers fractional lengths.
- [ ] **LAY-09 · CSS priority 3 / L3:** `minmax`, explicit row tracks, intrinsic and fractional distribution, repeat/empty-track collapse and signed line placement. Land independently tested slices; reuse existing area helpers.
- [ ] **LAY-10 · CSS priority 4 / L4:** Fixed-height forward column wrap is an explicit opt-in in both walks; legacy `wrap = true` remains row wrap. Padding, cross percentages, bounds, stretch and paragraph resizing are regression-tested; auto-height, wrap-reverse, ratio-dependent cross sizing and broader intrinsic cases remain open. Paired measurements found a ~2.5% median dashboard regression after isolating the new dispatch and a slower column fixture; see `ENGINE-COMPARISON.md`. Stable visual `order` separate from focus, first/last baseline, separate scroll vs paint extents, sticky and clipped children also remain.
- [ ] **LAY-11 · CSS priority 5 / L3:** Document/test span degradation; offer wider caller-owned occupancy/track scratch only with evidence from LAY-04. Preserve 224-byte Node and no-alloc default.
- [ ] **LAY-12 · T-B / L5:** Extract shared rules one discrepancy at a time. Compare incremental and from-scratch results after mutations. Add missing oracle families and CSS references without widening tolerance.
- [ ] **LAY-13 · T-C / L5:** Count style loads, text measurements, flex freezes and dirty placement first. Test paragraph reuse/invalidation and scratch changes only where measured. Check 32-bit cost and hit-test/accessibility behavior.

## Product, hardware and comparison evidence

- [ ] **AUD-04 · D3 follow-up:** Real browser focus, IME, accessibility and old-canvas input after forced fallback. Record the earlier waiver as a test gap, not a pass; carry it forward only with owner approval.
- [ ] **AUD-05 · D6/P7 / U1:** Resolve every remaining legacy dimension guard entry; verify default and Material 3 themes, switching and hit regions.
- [ ] **DESIGN-01 · P6 / component polish:** Review actual before/after renders, fix shared components rather than masking defects in the gallery, and preserve each design's identity. Work by family: actions and fields, navigation and lists, then cards/status/overlays. Check registered designs in light/dark, pointer/touch density, narrow layouts and interaction states. Record visual evidence, focus/contrast/hit targets, and layout/paint cost. See [POLISH.md](POLISH.md).
- [x] **AUD-06a · D6 iOS simulator smoke:** `examples/gallery-ios` runs Sumie CPU through a UIKit scene (`f36c87f`). Existing screenshot `/tmp/sumie/fusuma-ios.png` (1206×2622); see [the host evidence](DESKTOP.md) for native regression tests and open interaction gaps.
- [x] **AUD-06b · D6 Android emulator smoke:** Reused the NativeActivity gallery in `81dac8b`. Android 14 arm64 rendered Sumie CPU; touch, ASCII input, Back and Home/return exercised. Screenshots: `/tmp/sumie/m-android-final.png` and `/tmp/sumie/m-android-dialog-back.png`. GLES offered RGBA where the presenter expects BGRA; GPU presentation and keyboard insets remain open.
- [ ] **AUD-06c · D6 phone integration:** Verify OS clipboard across apps, marked-text/keyboard behavior, insets, resume and focus on both hosts. Keep simulator and physical-device evidence separate. iOS clipboard and marked text are absent in the new example, not merely untested.
- [ ] **AUD-07 · D6 e-paper:** Named panel evidence: partial/full refresh, sleep/wake, ghosting and transfer windows. Blocked until hardware is available.
- [ ] **LAB-01 · U2–U4:** Separate go/no-go prototypes for container adaptation, variable-height virtual-list anchoring, anchor fallbacks, layout-change stream and shared tracks. Record correctness, scratch cost and measured tradeoffs per prototype.
- [ ] **BENCH-01 · Benchmark handoff:** Publish pinned, reproducible Sumie/Vello and Tsubo/Taffy comparators with matched inputs, raw runs, machine/features and median/tails. Separate cold, warm, idle, damage, resize and animation; cover the report matrix. Record unavailable Metal/Vulkan/DX12/browser/MCU results as such, never infer a ranking from an untested device. See the [benchmark contract](ENGINE-COMPARISON.md#benchmark-contract-and-handoff).

## Independent quality and performance evidence

At `4b9f826`, the full quality gate, scoped clippy, 95 host/renderer library tests, and 56 adapter-required GPU tests passed locally. In 16 alternating release-process pairs against `ba7818e^`, reused TextShader median/p95 went from 796.5/819.8 to 734.35/751.75 µs; radial from 541.5/561.3 to 245.95/257.05 µs. Checksums matched. These are medians of process summaries under shared build load, not pooled frame tails. Cache churn and batch reuse timings were not independently repeated. The Windows path-cache comparison was isolated from backend-specific blending in `f17c09c`; CI on that commit passed.

## Release decision

No version bump, tag or publish until both reports are closed against this checklist and CI plus Codeberg mirror are green. Any scope deferral needs the owner's explicit approval recorded next to the open task; do not use lack of hardware as an automatic waiver. The Wayland desktop shell in [DESKTOP.md](DESKTOP.md) is separate, deferred to the owner's Linux machine.

# Fusuma dependency audit and agent work plan

Baseline: `main` at `7b6ff2e` (0.3.0 manifests). Analysis only. This is a proposed work order, not a change to the canonical queue or permission to release. Start with D1. Do not start by merging crates.

## Evidence and scope

CodeGraph 1.6.7: complete index, no pending changes or parse errors, 410 files, 16,585 nodes, 99,544 edges. Explored Program/Renderer/damage, grid packing, input/IME, accessibility and web recovery. Used Cargo metadata for crate edges, not Rust symbol counts. Checked CI and plan claims against source. `nu scripts/ci/layers.nu` passed. No builds, full tests, benchmark, browser, device or live registry verification. Counts are structural, not performance or quality scores.

Reproduce from repository root:

```sh
codegraph status -j
cargo metadata --locked --offline --format-version 1 --no-deps
nu scripts/ci/layers.nu
cargo tree --locked --offline -p fusuma -e normal,build --prefix none --format '{p}' --no-default-features | awk '$2 ~ /^v[0-9]/ {print $1, $2}' | sort -u | wc -l
```

### Where change propagates

33 workspace packages, 70 normal and 28 dev local dependency declarations. Counts below include optional and target-specific normal edges, examples and tools; exclude dev edges and the starting crate. They are upper bounds for one feature/target selection. Out-of-workspace consumers such as ESP need separate checks.

| Dependency | Direct workspace consumers | Reachable consumers |
|---|---:|---:|
| tsubo | 2 | 25 |
| fusuma-render | 14 | 24 |
| fusuma-icons | 5 | 21 |
| fusuma-cells | 5 | 19 |
| fusuma-anim | 2 | 18 |
| fusuma-ui | 7 | 17 |
| fusuma-text | 3 | 14 |
| sumie | 3 | 13 |

- Geometry flows from `tsubo` through `fusuma-render` and `fusuma-ui`. A geometry change reaches far more than layout tests. CodeGraph reports 74 caller references for `Renderer` (`crates/fusuma-render/src/renderer.rs:59`) and 20 for `Program` (`crates/fusuma/src/reactive/program.rs:43`). References include imports and tests; not counts of implementations. Prefer additive defaults and conformance tests over required trait methods.
- `fusuma-ui` does not require `sumie` in production. Its dev dependency exercises real pixels. Likewise, `sumie → vello-oracle` is dev-only. Don't mistake test cycles for shipped dependencies. Desktop and embedded depend on the gallery for development, not as ordinary library consumers.
- **Block naive CRATES C2 merge.** `sumie --features text → fusuma-text → fusuma-render`; folding render into sumie and redirecting text to sumie creates a cycle. `fusuma-ui` also needs the contract without the engine. Keep the contract separate unless an experiment first removes the reverse edge and preserves the minimal build. `fusuma-palette → fusuma-ui` has no reverse workspace consumer today; don't add one to implement C5. Generate data outside the runtime graph or separate pure color math first.

### Feature cost boundaries

Distinct package name/version pairs including root, normal + build, `aarch64-apple-darwin`, locked tree command above with flags replaced. Not binary size, startup latency or heap measurements.

| fusuma flags | Count | Interpretation |
|---|---:|---|
| `--no-default-features` | 8 | All workspace packages, no external dependencies |
| same + `--features alloc` | 8 | Same packages, not necessarily same code |
| same + `--features sumie` | 17 | Bitmap/embedded-graphics path |
| same + `--features text` | 71 | Parley and fonts without sumie |
| defaults | 84 | CPU, runtime text and preset |
| defaults + `--features vector` | 85 | One extra package |
| defaults + `--features gpu` | 130 | wgpu path |

Runtime text is a bigger graph step than adding GPU here. Protect opt-ins; no evidence yet for replacing Parley. `crates/fusuma/Cargo.toml:16–76` uses weak forwarding (`sumie?/…`); test consumers in isolation. Workspace all-features success cannot establish these boundaries.

## Ordered work packages

### D1 — Release-order regression and publish eligibility (first, independent)

**E3 evidence (this change):** the metadata-driven publish-order regression rejects the actual vector-before-sumie inversion and a missing sumie, while the current 21 entries pass. It checks versioned dev dependencies, including explicit wildcards, workspace inheritance, renamed and target-specific entries; path-only dev dependencies are excluded. Metadata at `fcc613d` reports 22 publishable workspace packages: `fusuma-platform-embedded` is Cargo-eligible but deliberately omitted from `PUBLISH`. The inaccurate `publish = false` comment was corrected; neither the manifest nor release policy changed. The `already_published` classifier already had tests (the audit's implication of no coverage is wrong); the new test covers 429 and unrelated errors. No publication or registry check was performed. Full quality gate and release workspace tests pass; 34 focused manual Nu mutations were killed (including two runtime-error kills).

**Observed:** `7b6ff2e` moved sumie ahead of fusuma-vector. `scripts/tests/test_project.nu:31` still excludes every dev edge. `crates/fusuma-vector/Cargo.toml:18–19` inherits a versioned sumie dev dependency; reversing that pair can pass today's order assertion. `scripts/ci/publish_crate.nu:37–47` dry-runs a batch but publishes individually. Batch resolution is not an order test. Current list has no inversion among versioned local edges checked. Separately, `scripts/project.nu:21–25` says embedded is excluded with `publish = false`; its manifest has no such field. Metadata allows 22 packages, PUBLISH lists 21. This is not evidence that embedded was published.

1. Extract a pure order validator in the existing Nu tooling. Add failing synthetic cases first: reversed vector/sumie, missing versioned dev dependency, missing normal/optional dependency, duplicate entry, publish-disabled member, unlisted eligible member. Include a passing path-only dev fixture like `sumie → vello-oracle`. Inspect normalized package manifests to distinguish retained versioned dev dependencies from stripped path-only ones; `req = "*"` alone cannot distinguish an explicit wildcard from no version. No network or publish in unit tests.
2. Enforce ordering on packaged local edges, not every dev edge. Check eligibility in both directions. Align embedded with documented exclusion (`publish = false`) unless owner changed policy; never add a release target implicitly. Keep this policy fix separate from validator changes if needed.
3. Done: old order fails naming both crates, current 21 pass, intentional test-only edges remain legal, Nu tests and `just check-all` pass. No tags, yanks, registry writes or claims about R3.

### D2 — Extend existing layer gate (W6/C4), then enforce feature isolation

**E3 evidence (this change):** the gate now traverses `cargo metadata --locked --all-features` resolved normal/build dependency edges by package ID, including external intermediates and optional or target-specific edges, and reports a shortest path and edge kinds; dev-only edges are excluded. Renderers and drawing support are explicitly classified, and an unclassified reachable workspace member is rejected. Regressions cover the original support→toolkit escape, external renamed and duplicate-name packages, oracle, builds, dev-only edges, optional targets, cycles and shortest paths. The actual all-feature graph passes; this conservative union is not a proof of any individual feature tree. That union alone did not prove per-feature isolation; see the follow-up below. Full C4 remains open.

**Feature-isolation follow-up:** `scripts/ci/layers.nu` now runs separate host-target `cargo tree` resolutions for bare, alloc, bitmap sumie, text, defaults and GPU, reporting dependency paths and linked versus build-inclusive package counts. Normal edges reject wgpu without GPU, Parley in bare/alloc/bitmap, sumie in bare/alloc/text, and Taffy/oracle in every selection; build-only paths separately reject Taffy/oracle. The union renderer gate still checks all targets. Script regressions (18), eight focused manual mutations, the complete quality gate and design check passed. Five warm runs on this Mac: old gate median/p95 0.508/0.546 s, new gate 14.360/16.069 s; five samples are a rough local diagnostic, not cross-machine timings. Feature trees do not replace embedded/wasm compilation, prove every feature combination, or enforce the full C4 table.

**Observed:** `scripts/ci/quality_gate.nu:80` already invokes `scripts/ci/layers.nu`. It checks direct renderer-to-toolkit edges by naming convention and platform source patterns. It doesn't walk through drawing support, and `vello-oracle` isn't a toolkit name. A normal `sumie → fusuma-text → fusuma-ui` or `sumie → vello-oracle` would escape that predicate. These are negative test examples, not current violations.

1. Add fixtures in `scripts/tests/test_layers.nu` for those paths, an unknown workspace crate, a legal dev-only oracle/gallery, a build dependency, renamed dependency and optional target edge. Retain platform checks. Classify workspace members by package identity, not only prefix. Traverse normal/build edges with a visited set, report shortest offending path and edge kinds; distinguish allowed test edges from production. Keep release ordering separate from production policy.
2. Add isolated resolved-tree checks for bare, alloc, sumie, text, defaults and GPU; reject wgpu in CPU-only, Parley in bare/bitmap, oracle and Taffy in shipped production paths. Check build tools separately from linked dependencies. Reuse `scripts/ci/embedded_matrix.nu` and existing wasm CI; don't replace cross-compilation with graph checks. Use counts as diagnostics, not fixed limits.
3. Done: injected violations fail with paths, real workspace passes, new member requires classification, CI runs the same command locally and remotely. Update W6 to say what is now enforced; don't mark all C2–C5 done.

### [x] D3 — Web scheduling and lifecycle (E4; manager-waived browser gaps)

**Observed:** `crates/fusuma-platform-web/src/web.rs:158–165` sets `scheduled = true` before discarding the animation-frame registration result. On registration error no callback clears the flag; future wakes return early. This is a source-level failure path, not a reproduced browser incident. `listen` at 583–591 forgets closures; `run` appends helper DOM and sets a single `PAGE` wake slot. CodeGraph: `frame:170 → recover_gpu:836 → install_canvas:870`; initial `install:728` also calls `install_canvas`. Full-page use and repeated mounting have different lifetime requirements.

1. First fix only scheduling: inject registration failure, release callback resources and reset pending on error, surface error once, permit next wake, no tight retry. Assert two successful wakes coalesce and failure followed by success draws once.
2. Decide whether one permanent app per page is the contract. If yes, document and reject duplicate starts before side effects. If remount is required, add an owned mount handle without silently changing existing `start` semantics. Track listeners, RAF/timers, helper DOM and wake registration; avoid an Rc cycle. Separate canvas-specific subscriptions from document listeners. Clean up on partial initialization failure and GPU canvas replacement.
3. Done: browser test mounts/unmounts repeatedly or verifies explicit duplicate rejection, one input → one delivery, retired canvas inert, focus/IME and accessibility preserved after forced GPU fallback. Build wasm plus real browser evidence; no claim of multi-instance support from cleanup alone.

**E4 evidence:** source inspection confirmed both findings. The host reserves one page-wide instance before startup, reports duplicate starts synchronously, releases a failed RAF callback and clears the pending flag, and ignores listeners bound to a retired GPU canvas. Native regression tests cover scheduling, callback disposal, duplicate reservations and canvas generations (13 generated and two manual mutants caught); wasm32 CPU/showcase checks and GPU clippy pass. In the manager's real browser, a duplicate instance was rejected, forced GPU loss left one CPU canvas (`data-renderer=sumie`), and an injected RAF failure was logged before a later wake advanced `data-frames` 5→6. This is a permanent singleton, not teardown or remount support. The manager waived the remaining browser checks: actual focus, IME, accessibility, and events dispatched to a retained old canvas remain unverified; wasm-only glue mutants were not run. The separate `setTimeout` registration failure path still ignores errors and is outside this RAF fix.

### D4 — Layout evidence before changing MCU limits (W4 → W5, A11b separately)

`crates/tsubo/src/wrap.rs:6,139,1696` explicitly limits row spans to the first 16 columns; a crossing span becomes one row. A1 improved the former limit, not arbitrary width. `docs/plans/AUDIT.md:77–92` also flags whole percentages, tree extent and potential copy/arithmetic costs. Treat the latter as hypotheses. Do not enlarge chip state to chase CSS parity.

- Establish W4 isolated benchmark and W5 Taffy fixture scoreboard per `TSUBO.md`. Include 15/16/17-column crossings, dense vs ordinary packing, fractional percentage cases and wrapped grow/shrink. Compare both tree and widget walks. Report pass/fail/intentional skip with reason, seed, target, toolchain, feature set, node/cursor sizes and timings. Keep Taffy dev-only.
- Give unsupported spans a tested diagnostic or documented fallback first. Only propose wider optional tracking after measuring real failing cases and memory. For A11b rerun the recorded 32 + 11 timeouts in isolation; report unresolved separately from killed/equivalent. Done: repeatable baseline, no silently dropped failures, `just layout-gate` green.

### D5 — Rendering correctness before acceleration (W9 → W3 → W7)

- W9: `crates/sumie/src/cpu/icon.rs:434` and `cpu/transform.rs:892` pin translucent stroke overlap without runtime text and premultiplied transform rounding. Split into two reproductions. Establish expected pixels independently before changing goldens. Compare bitmap/text, CPU/GPU, clips and partial vs full repaint. Record if a difference is intentional.
- W3: cover unequal corner radii in shadows. Start with renderer conformance and shadow damage bounds, then CPU, then GPU. Include asymmetric, zero-radius, clipped and animated cases. Uniform corners must retain current pixels.
- W7: `crates/fusuma-render/src/shader_text.rs:306` implements `shade`, not WGSL. This is a parsed shader language, not missing text shaping. Instrument fallback frequency and cost first. Preserve integer semantics, unsupported-expression CPU path and cached reuse. Require GPU-path evidence and CPU pixel parity, not merely a matching fallback screenshot. Defer S6 retained chunks/threads until traces show dominant work.

### D6 — Product readiness, not new dependencies

- P7: rerun the existing composed-dimension guard; `NEXT.md` lists 38 legacy lines. Migrate or justify each against theme tokens. Verify default and Material 3, theme switching and hit regions; don't remove guard coverage.
- Phone: `crates/fusuma-platform-desktop/src/clip.rs:19` documents in-app-only clipboard on phones. Confirm OS clipboard requirements and actual host used before adding platform glue. Test copy/paste across apps, keyboard insets, resume and focus on Android/iOS. `fusuma-platform-mobile` cross-checks alone don't validate an OS host.
- E-paper: `crates/fusuma-platform-embedded/src/eink/README.md:4` records bus tests, not panel verification. Capture partial/full refresh, sleep/wake and ghosting on named hardware before promoting support. Mark unavailable hardware explicitly.

## Execution contract

Read `docs/plans/README.md`, `NEXT.md`, relevant package plans and Fusuma/Rust skills first. Recheck HEAD, dirty files and recent commits. For standalone assignment take D1 only, then hand back results. D2 shares CI tooling with D1; serialize edits. D3 and layout baselines can run independently in separate worktrees. Coordinate W3/W7 on renderer APIs. Follow repo gates and update evidence in canonical plans only after passing. Stop for plan conflicts, public removals, larger Node, new no_std dependencies or relaxed oracle tolerances. Report each package as: evidence before → change → failing/passing command → residual limitation. No release actions.

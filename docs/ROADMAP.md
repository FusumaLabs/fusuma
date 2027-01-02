# Fusuma UI Toolkit roadmap

Fusuma is a native Rust UI toolkit from microcontrollers to desktops and phones: no webview, no HTML, no CSS.
`[x]` is done (with the evidence), `[ ]` is not. Numbers are measured unless they say otherwise; the S3 watch is the
Waveshare ESP32-S3-Touch-AMOLED-2.06 (410x502), the P4 the Waveshare ESP32-P4 7" (1024x600).

## Order of work

1. **GUI renderers**: one renderer, sumie, on the CPU (done: chips, desktop, web) and on the GPU (in progress, S3).
2. **UI components and logic** (done, see [Toolkit](#toolkit)).
3. **TUI** (done, see [Text UI](#text-ui)): the showcase runs in a terminal, over a serial console and on a panel.
4. **Web** (done, see [Boards and platforms](#boards-and-platforms)).
5. **The Elm-style view layer** (in progress, see [View layer](#view-layer)): one program shape from an ESP32-C3 to the
   web, declarative, with no allocation on the chip.
6. **One screen description, phones and e-paper** (built, not run on hardware; see [Screens](#screens-one-description-on-every-platform),
   [E-paper](#e-paper-reflective-panels) and [Mobile](#mobile)): the Sticky and the phone hosts are next to test.

## 0.5.0 qualification and open work

0.4.0 is published. This is the 0.5.0 implementation queue, not a release sign-off.

- [ ] **PureOS / Librem 5 reproducibility:** `scripts/linux-mobile/librem_build_run.nu` adds a single controlled unsigned package invocation with checked source commit, selected tool bytes and a fresh output directory. Synthetic fake-tool tests exercise separate output directories and failure controls only; source archive-to-vendor binding, real PureOS builds, independent byte-identical rebuilds, image construction and hardware acceptance remain open. See `examples/showcase-mobile/linux/packaging/README.md` for assumptions.

- [x] **Disjoint toast ink (`cc7b2ab7`):** preserve overhanging label ink outside the active toast's travel and shadow bounds. Retained/fresh rendering and toast-exit damage have targeted regressions. Hosted CI, Chromium, seed-7 oracle and Security passed.
- [x] **Fixed wrapped-column percentages (`748d5a2b`):** both walks resolve child percentage heights against the fixed parent's inner height. Intrinsic parents with merely a finite maximum keep the indefinite fallback. Folded, inherited and other sources of definiteness are not covered by this fix.
- [x] **Dense overflow oracle (`ef90cc7a`):** three alloc row-dense overflow and backfill cases match Chrome within 1 px in the toolkit and both Tsubo walks. [Scope and reproduction](plans/DENSE-OVERFLOW-BROWSER.md). This is not coverage of spans, explicit placement, no-alloc dense or column-dense flow.
- [ ] **Indexed batch production control:** a fixed 12-column nested template and differently sized root template use reversed caller order, short-scratch atomicity and reused seen bits against independent rectangles. The exact-source oracle control rejects zero tests and runs in GitHub/Gitea configuration; four compiled mutants were caught locally. Hosted qualification and general wide-grid proofs remain open.
- [ ] **Layout and proofs:** whole-tree borrowed toolkit templates and incremental invalidation; remaining CSS alignment and sizing boundaries; hosted short-extents and three-rectangle damage proof verdicts without reducing domains, assertions or unwinding checks. The opt-in `layout_extended_wide` root walk has targeted standalone controls for caller-owned row-span state past column 16; compact performance, browser and toolkit parity remain unqualified.
- [ ] **Second engine audit:** match tall-item and nine-column placement timings against the width-prefix baseline, including alternating footprints and the single-row control. Repeated-footprint search bounds do not remove every quadratic case. Continue intrinsic track sizing, `minmax`, auto-fit/auto-fill and scratch diagnostics without growing `Node` or requiring allocation in standalone Tsubo. Separate-item auto/fixed-minmax max-content sizing has narrow single-fill and multi-fill controls; the latter is standalone-tested with a pending exact-SHA Chromium fixture. A further narrow auto/minmax case with spans exclusively over flexible tracks has standalone controls and a pending exact-SHA Chromium fixture; an isolated auto/minmax-only span now has standalone controls and a pending exact-SHA Chromium fixture, while general intrinsic sizing still needs independent qualification ([details](plans/INTRINSIC-MINMAX-FILL-CONTROL.md)).
- [ ] **Off-surface effects:** an explicit CPU RGBA8 opaque-rectangle caller now has bounded sigma 1–16 blurred shadows and padded-filter pixel controls. It does not route ordinary filter layers or support arbitrary content, transforms, masks or RGB565; hosted qualification and the general bug remain open ([scope](plans/OFF-SURFACE-FILTER-CAPTURE.md)).
- [ ] **Responsive auto-fit:** `auto_fit` provides a no-allocation count for definite-width, uniform flexible columns with ordinary single-track auto-placed children; callers must handle an empty grid. Standalone exhaustive controls and an independently specified Chromium fixture exist, but browser, toolkit geometry and explicit placement/span support remain open ([scope](plans/AUTO-FIT-COUNT.md)).
- [ ] **Renderer performance:** keep compute Vello 0.12.1 results from the second audit separate from Vello Hybrid results; stable geometry and changing-path throughput are different workloads. Qualify atlas batching, shader fallback diagnostics/native lowering, and shadow-region parity before optimization claims. The synthetic full-surface shadow does not establish a production oversized layer. Continue Cyberdeck hatch and Charts tails with matched pixels and completion boundaries; keep blocking completion until evidence supports a change. Host submission timings, GPU timestamps and physical presentation are separate observations.
- [ ] **Release:** complete [0.5.0 preflight](plans/RELEASE-0.5.0-PREFLIGHT.md), package and independently approve all 21 real archives, execute every offline registry prefix, and qualify the exact release commit including native macOS. Synthetic fixtures and routine Darling CI are not substitutes. Do not tag before qualification.
- [ ] **Published starter:** an isolated locked/offline build runner now binds the starter manifest, lock inventory and Cargo-selected binary to a receipt; synthetic controls only, no published starter build or Tectum qualification yet ([scope](plans/STARTER-PUBLISHED-BUILD.md)).
- [ ] **Device and consumer acceptance:** execute Android, iOS and named Linux shell/Lomiri acceptance on authorized hosts. Doctor checks are host indicators, not hardware acceptance. Tectum uses published Fusuma; consumer validation against 0.5.0 is separate from main-branch verification.

## Resident paints and effect motion

[Evidence and commands](plans/engine-residency/README.md) · follow-up to the fifth audit.

- [x] Lower checked abs and clamp, gate the clipped resident shader against native and CPU output, and separate initialization from warm completion.
- [x] Plan old/new damage for caller-declared isolated blur and shadow ink; verify motion, insertion and removal against full CPU frames.
- [x] Characterize incomparable Tsubo shapes on a quiet host. Reject four floors as a default: higher memory and slower small-item placement.
- [x] Match opt-in integer sine lowering against CPU residues and extreme inputs. Default routing still falls back.
- [x] Match bounded convex polygon compute and fixed RGBA shadow replay controls against references. General paths and a bounded alpha atlas remain open.
- [x] Verify clipped partial redraw against full CPU frames, including ordered background and sibling replay, clip changes, insertion and removal. Test harness only.
- [ ] Qualify automatic routing on multiple adapters; integrate scene-level bounds only with complete ink and fallback contracts.

## Fifth engine audit: integration and remaining gates

[Implementation plan and controls](plans/ENGINE-FIFTH.md) · [diagnostic baseline](plans/engine-audit-10d7d4f4/README.md). These update the historical fourth-audit queue below; no release or timing qualification is implied.

- [x] Reuse first-fit lower bounds across containing dense footprints; prove short-scratch failure atomicity and three-shape scan limits.
- [x] Support checked signed division/remainder and explicit native GPU-resident text paints. Keep ordinary shader routing unchanged.
- [x] Improve cyclic probation and mixed shadow retention behind their existing switches. Two-choice admission now settles after two laps on the 32×32 Metal fixture (third lap: 1,024 hits, zero misses). Profile-only `COVERAGE_WORK` counts flattened edges and sums conservative 16px tile boxes; GPU coverage execution remains open.
- [x] Recover the eight-commit stack through `0eeda495` (including snapshot auto-fit and isolated CPU tile shadows), Glass IME contrast, fractional overflow and independent compositing controls.
- [ ] Qualify embedded stack and incomparable footprints, mixed workloads at fixed memory, cross-adapter parity, GPU alpha reuse and selective GPU path coverage. Automatic effect planning and automatic shader routing remain separate work.

- [x] Compare bounded hint capacities on incomparable dense footprints against independent first fit. Row visits only; no production algorithm or general complexity claim ([scope](plans/engine-residency/README.md#how-many-hints-it-takes-and-why-four-is-not-a-number-to-pick)).
- [x] Validate disjoint tiled damage and opacity-specific shadow cache keys against CPU pixels in test-only controls. Production scene planning and a GPU alpha cache remain open.

## Fourth engine audit: priority and acceptance (2026-12-30)

The audit at `53c91405` and the separate test-only check at `b2a2f617` are **diagnostic**, not 0.5.0 qualification. Original local evidence is under `docs/plans/engine-audit-53c91405/` in the audit checkout; it is not part of this commit. No item below is completed by the audit prototype. The M4 Pro / Metal timed loop was on AC at one-minute load 6.29 → 4.35, above the ≤2.0 qualification limit. Its observed 300,000 Taffy 0.16.1 grid cases had zero outside-tolerance failures, but **55,998 were classified overflow-policy differences**, not CSS parity. See [benchmark scope](BENCHMARKS.md#fourth-audit-diagnostic-queue).

1. [ ] **Alternating dense footprints:** replace the single-footprint cliff only after exact first-fit and short-opening backfill match an independent oracle for 1–16 columns, alternating two and at least three footprints, eviction and short-scratch failure atomicity. Preserve caller-owned scratch, integer `no_std`/no-alloc Tsubo, compact `Track` and 184/224-byte `Node`; measure `Packer` size and embedded stack as well as deterministic row probes. Qualify repeated, alternating and single-row controls with matched geometry and exclusive balanced timings; two hints are not a general complexity guarantee.
2. [ ] **Admission cycling:** instrument set occupancy, collisions and eviction under profiling, then test cycles of varying period/associativity at fixed memory budget alongside isolated streaming and stable controls. Verify full path/stroke equality on cache hits, identical pixels, hit/miss and upload counts. The audit's 32-phase cycle fell from 8,192/8,192 hits to 3,528/8,192 with admission; it remains feature- and runtime-off by default. Application lifetime hints are a proposal, not an implemented API. **Partial (test-only receipt):** `profile_admission_cycle_cohorts` measures cycles of 64, 224 and the reference 1,024 recurring fingerprints plus one mixed 16-recurring/16-one-shot cohort, each at 1,024 path draws against the same 15,104-byte table, and checks hits/misses/uploads, one admission observation per miss, and settled-cache pixel identity against a fresh upload; on one Metal host every settled cycle lap was 1,024 hits with zero uploads and the mixed lap split 512/512 with 32 uploads. The stated table bytes are now a checked value (`Gpu::path_cache_admission_table_bytes`). Associativity cannot be varied without a production change, the mixed cohort recorded no evictions at this budget, other adapters and streams larger than the table remain unmeasured, exact hit identity still rests on the unit controls, and no timing was taken.
3. [ ] **Effect bounds:** derive checked input, output and damage regions from actual kernel reach, offsets, clipping and old/new positions; reject or conservatively fall back for unsupported transforms, backdrops and nested effects. Compare full/tight pixels for blur and shadow, including edge clips and scratch limits, before connecting a planner to a real production caller. The full-surface audit fixture does not establish that a production widget overallocates.
4. [ ] **TextShader lowering:** validate a bounded expression subset against the CPU's signed, saturating integer semantics, including intermediate overflow and domain boundaries. Compare CPU and GPU pixels and diagnostics on supported devices; unsupported expressions and unavailable routes must use the existing deterministic CPU fallback. A native WGSL ramp comparison is not yet a compiler or shader-as-paint implementation.
5. [ ] **Mixed-style shadows:** test alternating styles, opacity, translation, clipping and eviction against exact CPU/full-render pixels. Bound actual retained allocation capacity as well as logical payload; separate transient allocation and upload traffic. Compare opt-in CPU run replay against any GPU-resident alpha design without changing draw order or default behavior. The one-entry exact-opacity trial is not a GPU atlas and remains off by default.
6. [ ] **Dynamic path compute:** first count flattened segments and conservatively affected tiles on matched stable, cycling and streaming scenes; keep CPU coverage as reference and fallback. Prototype GPU-resident commands, flattening and tiled coverage only behind explicit compatibility checks, with ordered composition, AA/clip parity and no-alloc/RGB565 controls. CPU host-stage timings are not GPU execution or physical display timings.

**Evidence queue:** the wide-root candidate `fd9ba312` has [CI](https://github.com/FusumaLabs/fusuma/actions/runs/52793877000), [Kani](https://github.com/FusumaLabs/fusuma/actions/runs/52793882433), [Chromium grid](https://github.com/FusumaLabs/fusuma/actions/runs/52793887531) and [seed-42 oracle](https://github.com/FusumaLabs/fusuma/actions/runs/52793892179) queued as of this update; the independent Charts auditor `3990c33c` has [CI](https://github.com/FusumaLabs/fusuma/actions/runs/52794210105) queued. No verdict is implied. Check exact source ancestry and rerun required gates on the final combined SHA before merging. Qualified performance still requires exclusive balanced ABBA/paired raw samples, matched geometry and pixels, median and tails, power and thermal receipts, and stable one-minute load ≤2.0; use `SUMIE_GPU_REQUIRED=1` for required GPU checks and distinguish completion from physical presentation. Native macOS `full_matrix=true`, 21 real offline registry prefixes, authorized device evidence, and owner release authorization remain separate 0.5.0 blockers.

## Open now (2026-12-16, from `docs/plans/`)

The plans' packages in their order (`docs/plans/README.md`); each line names what is left, the entries below have the
evidence of what is done. `docs/plans/NEXT.md` holds the evaluation of 2026-12-16 and the queue of small packages
(W1 to W7) a worker agent takes one at a time.

- [x] **Release and layer checks (E3):** metadata-backed publish-order tests include versioned dev dependencies; the old vector-before-sumie order is rejected. Embedded is Cargo-publishable but intentionally excluded from the unchanged release list. The layer gate traverses resolved normal/build dependencies through workspace and external crates, ignoring dev-only edges. Quality gate, release workspace, design check and 34 focused Nu mutation checks pass; feature-isolated graph checks remain open (DEPENDENCY-AUDIT D2).
- [x] **Density (P1):** `Theme::with_density` keeps Comfortable as the default and selects Compact pointer controls, rows and padding from design data. Desktop and web send Compact; Android and other touch/embedded hosts keep Comfortable. `[theme] density` overrides the host, without switching on desktop touch. Gallery pictures compare both densities in Fusuma, Glass and Cyberdeck; real touch hardware remains untested.
- [x] **Flat page cards (P3, `ca8c068`):** the design's typed card policy resolves a requested Raised level for layout and paint without changing the node's request; Fusuma cards are flat, floating sheets stay, and Glass/Cyberdeck renders are unchanged. Regressions cover theme switches, margins and floating levels; release workspace, clippy and layout gate pass. The P2 line audit and its scoped shell reduction are in `docs/plans/POLISH.md`; the rest of P2 remains open.
- [x] **Material 3 baseline roles (M1a–c, `b0857de`, `6bbce95`):** 23 typed extra roles with a static dark/light pair, baseline palette and generated tokens; 27 role pairs pass contrast in both modes. Existing palettes keep their colours and switcher order. Workspace release tests, clippy and design check pass; layout gate and gallery pixel comparisons were not run while other workers edit the tree. Values and pair list have not been independently checked on m3.material.io. Runtime HCT pair ownership remains M4b.
- [ ] **sumie S2 leftovers:** text at run time not ticked in the plan (done on the desktop; bitmap emoji CBDT and sbix
  missing, atlas pages not shared with the GPU engine); a shape whose corners differ casts the shadow of its largest
  radius; the filler's cost per row; `complex_scene` re-measured
- [x] **Select effects (2026-12-16):** `Decor::select_fx` (`SelectFx`: Glitch, Flicker, Scan, Split; None by default, each design
  can set it, `Theme::with_select_fx`, the gallery's Effects page has a picker) plays a 360 ms burst on the list row or tab just
  chosen; none on a theme without motion. A design names it in its TOML (`decor.select_fx`, a typo stops the generator); a container overrides it, typed: `Tree::set_select_fx(container, Some(SelectFx::Scan))`, `Some(SelectFx::None)` for still, `None` for the design's; in views `column(..).select_fx(SelectFx::Scan)` (nearest container wins, 4 places per tree; `Tree::select_fx_of(item)` says what would play). Next: more kinds for Cyberdeck (decrypt text, hologram, chromatic split on the text).
- [ ] **sumie S3, the GPU engine:** `TextShader` to WGSL; exact on lavapipe and WARP too (the blend in the shader),
  only if wanted
- [ ] **sumie S5, effects:** Kawase backdrop with the full `BackdropFx`, `Paint::Shader`, `Filter::Shader`, the screen
  shader (SHADERS H3, the fragment shader door), turning borders, glow, kept layers with transforms; a Compositor
  gallery section and a Hyprland-like showcase
- [ ] **sumie S6:** retained chunks by node, instance buffers written in part, GPU strips for large paths, CPU threads;
  measured in instructions for "one label changed"
- [x] **Tsubo LAY-05 first timeout clusters (bounded test slices):** Isolated `Kids::fill`, `Kids::placed`, `free_run`, `Spans` and `Wrap::line` reruns caught 26 historical mutants; T07, four `FlowGrow::solve` mutants and T30 remain timeouts, and a T09 dense-layout test separately timed out under a mutant caught by its direct test. The other 11 historical toolkit mutants were not rerun. The latest slice's exact-tree gate protocol is in the inventory. Results and reproduction are in `docs/plans/LAY-05-TIMEOUTS.md`; LAY-05 remains open.
- [x] **Tsubo LAY-04 scoreboard slice:** Thirteen named Taffy cases classify both walks, grid/scratch fallbacks, fractional percentages and wrapped row/column grow and shrink. The historical six-case benchmark in `docs/plans/lay04-bench.json` compared Taffy's rounded geometry; one fixture has unrounded half pixels and is not exactly matched. The new non-timed gate checks five integral flex cases and one grid, with two fractional rejection controls; current-source direct Rust build passed, hosted qualification is pending. Reproduction and limitations are in `docs/plans/TSUBO.md`. Broader construction/allocation workloads, external browser fixtures and the whole-suite `bench.json` remain open.
- [x] **Tsubo dense fallback bounds (test slice):** A scratchless reverse-order fixture pins exact sibling visits at 16-child batch boundaries and through 6,400 children; an independent first-fit reference checks hole-filling with multi-row spans. This documents, not removes, quadratic fallback behavior; packing row-probe instrumentation remains open in LAY-03.
- [x] **Tsubo fixed-height column-wrap slice:** Explicit `column_wrap` / `Tree::column_flow` shares the wrapping cursor across both walks and preserves legacy row wrapping. Definite cross percentages, bounds, padding, stretch and width-dependent paragraph restyling have regressions; Node remains 224 bytes. Benchmarks found a repeatable dashboard cost and a slower transposed column fixture, documented in `docs/plans/ENGINE-COMPARISON.md`; auto-height and the remainder of LAY-10 stay open.
- [x] **Tsubo fractional percentages:** `Length::PercentBasisPoints` uses integer nearest-pixel rounding (ties up), saturates, preserves legacy wrapped sizing and keeps Node at 224 bytes. Taffy and both walks have regressions; gates, mutation and busy-host batch benchmark evidence are in `docs/plans/ENGINE-COMPARISON.md`. The larger CSS sizing preset remains open.
- [ ] **TSUBO T0-T6:** a layout benchmark and `bench.json`, Taffy's fixtures as a score, `Style` in two parts, one
  algorithm under two walks, CSS coverage and oracles (no phase ticked; the review's four flex bugs are fixed and the
  baseline rule is one function, `flex::lined`)
- [x] **Thin tests** (measured with `cargo mutants` in NEXT W1 and W2): tsubo done (W1, `abb4f60`: `anchor.rs` and
  `flex.rs` 311 mutants, 0 missed; 29 had lived, among them the gap in `anchor::place`'s fit, sticky margins, `hold`,
  `by_ratio` rounding and `Plan::solve`; three conditions no input reached are gone); sumie done (W2, `6ab21e8`,
  `e67214a`, `9c19eba`: `cpu/icon.rs` 43 missed to 0, `cpu/text.rs` 91 to 0, `cpu/transform.rs` 106 to 3 that sit on a
  float boundary no pixel reaches; measured with `--features text,icons -- --lib`, since the default features compile
  none of the three files; two `KNOWN` pins: a translucent icon drawn shape by shape is blended twice where strokes
  cross, and a colour read between scratch pixels comes back a level too bright)
- [ ] **ELEVATION 2-7:** six levels and the spec as data, no room taken (ink rectangles in damage), tone, state and
  motion of levels, roles, scrim, gallery (level 1, `draw_elevation`, is done)
- [ ] **MOTION M1-M6:** motion tokens, enter/exit/stagger, scale and rotate, two axes, kept layers in motion, the Motion
  page (nothing started)
- [ ] **Component polish (P6/P7, partial):** reactive select signals its open/closed state with the existing button icon slot, and its menu spacing follows active theme tokens on rebuild. Regressions cover disclosure and menu spacing. Gallery Pickers and a standalone open menu were inspected. The Components gallery no longer inserts an unlabelled extra mascot before its tiles; Cyberdeck's selected hatch is lighter so text retains 7:1 contrast across its seven palettes. The gallery sidebar uses a scrollbar rather than a fade over its labels. The full component, state and density audit remains open; see `docs/plans/POLISH.md` for render coverage and select-rebuild microbenchmark.
- [ ] **iOS gallery host (partial):** unpublished `examples/gallery-ios` runs the shared gallery via sumie CPU in a UIKit scene on an iPhone 17 simulator. Native tests cover touch translation, committed text/backspace, keyboard transitions, insets and resizing; 34 mutants caught, 2 unviable. The screenshot `/tmp/sumie/fusuma-ios.png` was inspected, but simulator interaction, marked-text IME, accessibility, Metal, hardware and timings remain unverified. See `docs/plans/DESKTOP.md`.
- [ ] **CRATES C1-C5:** the half release yanked and made impossible, small crates merged, phones by target, the layers
  checked in CI, the palette as the source of colours
- [ ] **REVIEW:** the five small API items, text (bidirectional, IME), release 0.3.0
- CI: `test (macos-latest)` is cancelled at about 15 minutes with no log on every run (not diagnosed)
- CI: the repository is public, so every job runs on GitHub's runners (no `CI_RUNNER` variable). The self-hosted
  runners (`proxmox-microlab-de`, `-2`; the old `proxmox-ci` names are left offline) are for private repositories:
  their runner group does not take public ones, so a job labelled `proxmox` here waits forever

## Where it stands (2026-12-08, from a CodeGraph and project pass)

- **Size:** 29 crates plus `tsubo`, about 139 000 lines of Rust in 300 files (128 000 code); CodeGraph indexes 14 000 symbols and 54 000 edges. 209 roadmap items done, 26 open (about half hardware or big redesigns). 105 components, 8 more than the catalog had a day ago, all in `design/components.toml`.
- **Where the weight is:** `fusuma-icons/names.rs` (generated, 12 500 lines), `examples/gallery/src/lib.rs` (5 600: the model, `update` of 430 lines and `screen` of 400), `fusuma-ui` `layout.rs` 3 900, `tree.rs` 3 600, `fusuma-render-integer/lib.rs` 3 400, gallery `pages.rs` 3 250. Longest functions outside tests: `cells_node` (650 lines, the text UI's painter), `paint_widget` (490), the gallery's `update` and `screen`, ESP `run_here` (260). These are the next candidates to split by concern, not by size alone.
- **Code health:** no `todo!`/`FIXME`; `unsafe` only in the ESP crate (FFI), the desktop host, and a few lines in `cells.rs`/gallery; clippy clean with `-D warnings` over all targets and features. 45 crates appear in two versions in the dependency tree (objc2, bitflags, syn, thiserror...): from `wgpu`/`winit`/`naga`, not ours to fix, watch at release.
- **Held by tests:** component catalog against the code (`design_catalog`), tokens against the Figma file (`design.nu verify`), the gallery at 14 widths (`frames.rs`), layout against Taffy, fuzz targets `ui`, `tree`, `charts`, `vector`, `draw`.
- **Weak spots, honest:** nothing has run on a phone, a screen reader or an outside app yet (the 0.3.0 release waits on it); the new Pickers cards and the Fusuma-system Components sheet were not looked at in a browser; the gallery's `lib.rs` is too big to read in one go; `file_drop` and `markdown` have no mutation check.
- **Next, in order:** (1) look at the new cards and fix layout; (2) the missing Dodai components above; (3) tokenize hardcoded numbers in components and the gallery and map each to the spec; sketches for the remaining drawn components with a pixel comparison; (4) responsive and foldable support (posture, hinge, multi-pane); (5) split the gallery `lib.rs` and the long painters; (6) the 0.3.0 release.

Where the watch stands, the same showcase on the S3 with ESP-IDF at 240 MHz:

| | First frame | A tap | A scroll step or page |
|---|---|---|---|
| Vello CPU with Inter | 558 ms | 47 ms | 311 ms |
| Integer renderer, bitmap text (before the work below) | 97 ms | 7 ms | 88 ms |
| Integer renderer, smooth text, shapes and paths, pixel-shift scrolling, the toolkit of this round (now) | 92 ms | 12 ms (small updates, average of 91 in a scripted run, worst 13) | 36 ms (a scroll step, average of 92, worst 42; 32 ms of it drawing: moving 232 KB of PSRAM, then the strip) |

## Decisions

* **Apps add one crate, `fusuma`**, a facade over the toolkit, the renderer choice and the backends (cargo features).
  The renderer crates stay separate: each is useful alone, and a firmware that only draws needs no toolkit.
* **One renderer, sumie, from a chip to a GPU** (`docs/plans/SUMIE.md`). Its CPU engine draws RGB565 on every
  microcontroller and premultiplied RGBA8 on a desktop, a phone and the web; its GPU engine (feature `gpu`, `wgpu`)
  draws the same picture to the bit in a texture, on a desktop window and on WebGPU in a browser (`webgpu`). The GPU
  engine leans on the CPU one for whatever is not yet a pipeline. Vello is the reference sumie's tests compare with
  (`crates/vello-oracle`, never published), not a dependency. Replaced: "Vello only", "the richest backend that fits
  in memory", `tiny-skia`, then "Vello where it has SIMD, the integer renderer elsewhere".
* **Configuration is data.** `fusuma.toml` (`[render]`, `[fonts]`, `[theme]`), board files (`board.toml`) and the
  font catalog (`catalog.toml`), each checked on load with an error that names the key, and a committed JSON schema.
* **A component exists once.** Devices differ in layout (size classes) and theme, never in forked widgets. A platform
  crate builds no widgets, lays nothing out and draws nothing; a renderer crate never depends on the toolkit (CI:
  `scripts/ci/layers.nu`). The gate also checks six isolated Fusuma feature trees and distinguishes linked paths from build-only oracle paths; full layer-table enforcement remains open (DEPENDENCY-AUDIT D2).
* **`fusuma-ui` and `fusuma-anim` are `no_std` with no allocator**: a fixed arena `Tree<N>`, text inline, fixed-point
  animation that behaves the same without an FPU.
* **Design systems plug in from outside**, for pixels and cells. Fusuma ships a plain theme, palettes and a theme
  interface and never imports a design system; Dodai maps onto it from `dodai-fusuma` (`dodai-ui` repository), its
  text-UI side a `tui` feature there. On a board the mapping runs at build time (`dodai-core` is `f32` and `std`).
* **Fonts beyond Latin are tiered.** Bundled: Latin and Romanian subsets. Desktop and phone get other scripts from
  system fonts through Fontique (to wire up; Fusuma never bundles CJK). A chip with PSRAM may get Greek and Cyrillic
  subsets as an option (size unmeasured). Unknown: whether `vello_cpu` draws colour emoji.
* **Right-to-left and complex scripts are later work, desktop and phone only.** A label probably renders right on
  Vello (Parley shapes and reorders), untested. The text field is known to be wrong for them (caret and selection on
  UTF-8 boundaries), and layout has no direction. Chips stay left-to-right Latin.
* **A text UI is a separate platform, not a renderer.** Through pixel primitives a checkbox is a box and a tick path;
  a cell grid would have to guess `[x]`. Tree, state, events, focus, scrolling, dialogs and the frame loop are shared;
  each widget's cell look is a second paint pass in `fusuma-ui` into a `CellSink` (decided: option A).
* **Effects and shaders are optional capabilities**: a backend reports what it can do, and widgets fall back to a
  plain fill.
* **The app is Elm; the engine underneath is retained.** An app is a `State`, a `Msg` enum, `update` (the one place state
  changes), `view(&State)` and `subscription`. Events are values, not closures. Underneath, views are cheap typed
  values that make the retained `Tree<N>` match them and touch only what differs, so layout, damage and pixel-shift
  scrolling stay incremental. Taken from Iced: the program shape, `Task`/`Sub`, `Wake`, message log and replay,
  presets, the simulator with selectors. Taken from Xilem: the typed `build`/`rebuild`/`teardown` lifecycle, tuples
  as children, `memoize`, effects tied to a view, stashed (hidden) nodes. Left out: Iced's rebuild, relayout and
  redraw of everything per message and its `Box<dyn Widget>`; Xilem's state-mutating closures, id-path routing,
  `Environment` and `alloc`. One engine everywhere: only the capacities (`Tree<N>`), the renderer and the effect
  adapters differ per target. Read against both sources (Xilem `xilem_core` `View`: `build`, `rebuild(prev, view_state)`,
  `teardown`, `message` along an id path, with the app state passed in; Iced `Widget`: `diff(tree)`, `layout`, `draw`,
  `update(event, shell)`, `overlay`, the `Shell` holding the redraw request): Fusuma's `View` has no `prev` (the tree is the
  previous state, so a rebuild compares against the node, not against an old view), no view state and no teardown (a node's
  removal is the tree's), and no message routing (a widget's action is turned into a `Copy` message by a table). What it
  adds is that every setter compares first and records exactly what it touched, so damage comes out of the diff instead of
  out of a second comparison of the drawn primitives (Iced) or being absent (Xilem, see below).
* **Components, variants, no lost messages.** A piece of a program with its own state, messages, `update` and `view` is a
  `Component` (`reactive/component.rs`); where it sits is a `Lift<Child, Parent>` type with no value (`lift!`), so the same
  component is placed twice (`Left`, `Right`) and inside another (`Then`) with no closure and no allocation, and a handler that
  carries a value is a non-capturing closure that names the lift. This is what stands in for Xilem's `map_state` and Elm's
  `Html.map`: both need a closure to capture, which a `Copy` message and a plain `fn` handler rule out. `Either`,
  `Either3` and `Either4` are views with variants: the same branch changes its node, another branch removes the old node and builds the
  new one in the same place (the tag is on the node, because the tree is the previous state); `Cx::rebuild` hands back the node
  that is there afterwards, so the views around it never hold a stale one. A `Runner` tells every message it had no room for
  (`Runner::lost`; a debug build stops at the first), and `Task::and` and `Sub::and` do the same past their caps. The tree
  is not handed out: `Runner::focus_node` is the one way in that is not an input or a message.
* **An open widget layer.** The built-in widgets are a closed `Kind` enum (no `dyn`, a known node size, nothing to allocate), and
  a widget from outside that set is a type that implements `Widget` (`fusuma-ui/src/custom.rs`) in a `static`, held by a node as a
  reference. It is not a base class: it says how big it wants to be, draws itself through a `Canvas` (and a `CellCanvas` for a text
  UI), takes `pointer` and `key`, steps in `tick`, and describes itself; the tree does the rest (focus, disabled, damage, scroll,
  accessibility, the simulator's selectors). Masonry's `Widget` and Iced's `Widget` are the same idea with `Box<dyn ..>` and
  `Box<dyn Any>` state; here the data is a few words in the node (`Pack`, `pack_struct!`) and the size is checked at compile time.
  The canvas is cut to the widget and starts at its corner, a press that turns into a scroll arrives as `Cancel`, Tab never reaches
  a widget, and a change of state repaints it. In a view: `widget(&METER, props).on_change(Msg::Set)`. Not yet: widgets that
  contain children (a custom container with its own layout), and text input.
* **Native only, MIT.** The web is a canvas drawn by Vello from WebAssembly, not a webview or DOM widgets. Fusuma is not published yet:
  no versions, no deprecations; breaking changes are fine.

## Crates

How the crates are layered (the same idea as Xilem over Masonry, or Iced over its widgets: the project-named crate is the API
apps use, the toolkit sits below it, and every host and every heavy dependency has a crate of its own):

```
fusuma                       the front door: the Elm API (Program, views, Task, Sub); the toolkit as fusuma::ui; feature switches
  fusuma-ui                  the complete toolkit: engine (tree, layout, damage, events), every widget, themes, hooks
    fusuma-render            the contract: the Renderer trait, geometry, colour, text types, conformance suite (no_std, no deps)
      sumie                  the renderer: the CPU engine (no_std, RGB565 and RGBA8) and the GPU engine (feature gpu)
      vello-oracle           Vello on the CPU and the GPU, only for tests (never published)
  fusuma-text, -fonts        shaping and bundled fonts (optional, by feature)
  fusuma-platform-*          hosts: desktop (winit), embedded (Board) + esp + eink, mobile (features android, ios, linux), tui (crossterm), console (any writer)
  fusuma-cells, -cells-panel the text UI
  fusuma-test, -palette      the simulator, palette generation
```

A crate is split from its neighbour only for one of three reasons: a heavy dependency (`wgpu`, `winit`, `crossterm`,
`esp-idf-svc`) that a chip must never link, a different target (`no_std` against `std`), or a different audience (backend
authors, app authors, platform authors). Features choose what an app gets: `sumie` (default), `gpu`, `webgpu`, `text`,
`fonts-*`, `icons`; **a chip never compiles `wgpu`** (`scripts/ci/embedded_matrix.nu` checks the ESP tree). Not done:
presets (`desktop`, `web`, `embedded`), folding `fusuma-platform` into `fusuma` (the ESP build script and the board
crates use it on its own).

| Crate | What | `no_std` |
|---|---|---|
| `fusuma` | **the front door apps add**: the Elm architecture at the top (`Program`, `Runner`, `Task`, `Sub`, the views `button`, `column`, `card`, `each`, `memo`, `animate`, `class`), the toolkit as `fusuma::ui`, and by feature `render`, `anim`, `platform`, `text`, `fonts` and the renderer backends | with `default-features = false` |
| `fusuma-ui` | the toolkit: widget tree, layout (measures only what changed), theme, palettes and style hooks, events, focus, scrolling, dialogs, menus, toasts, tabs, text and wrapped text, gestures, slides, virtual lists, hidden nodes, app ids, the semantic tree, the cell paint pass, `Shell`, `App`, `Wake` | yes, no allocator |
| `fusuma-test` | the simulator: find, click, activate, type, time, messages, scripts, PNGs, on a program | no |
| `fusuma-palette` | palettes from a seed colour in OKLCH with readable text guaranteed | no |
| `fusuma-vector` | SVG and Lottie pictures (a subset), parsed and drawn through the `Renderer` trait; `std`, no dependencies | yes |
| `fusuma-avatars` | avatars from any seed (robots, creatures, identicons, glyphs, orbits) at 8, 16 or 32 cells; `no_std`, no dependencies | yes |
| `fusuma-anim` | fixed-point easing, tweens, keyframes, springs, fling decay, clips, an animator, drag helpers | yes |
| `fusuma-render` | the `Renderer` trait, geometry, colours, paths, text styles, the conformance suite | yes |
| `sumie` | the renderer: exact-area coverage, shadows, gradients, pictures, filters, layers, transforms, text from atlases or laid out at run time, in RGB565 and RGBA8 (`cpu/`), and the GPU engine on `wgpu` (`gpu/`, feature `gpu`; `webgpu` in a browser), the same picture to the bit | yes (more with `alloc`) |
| `vello-oracle` | Vello on the CPU (and on the GPU with `gpu`) behind the trait, only to hold sumie to (never published) | no |
| `fusuma-text` | Parley layout over the linked font families, cached | with alloc |
| `fusuma-fonts` | the font catalog (families, presets), `FontSet`, glyph atlases made at build time | yes |
| `fusuma-platform` | the renderer choice, settings (`fusuma.toml`) and board files (`board.toml`) | yes (`toml` needs `std`) |
| `fusuma-platform-embedded` | what every board shares: `Board`, `Driver`, the renderer surface, touch tracking, timing | yes |
| `fusuma-platform-embedded::eink` | e-paper, a module of the embedded crate: one-bit packing, batched refresh, SSD1680, SSD1677, SSD2677, the Sticky's panel detection (unpublished, not run on a panel) | yes |
| `fusuma-platform-esp` | ESP-IDF runtime and drivers per controller; boards are files (not a workspace member) | no |
| `fusuma-platform-desktop` | a `winit` window, sumie on the GPU (feature `gpu`, no read-back) else the CPU | no |
| `fusuma-cells` | the text UI's cells: grid, diff, ANSI encoder, key and mouse decoder, wide characters | yes |
| `fusuma-platform-tui`, `fusuma-platform-console` | the text UI in a terminal (`crossterm`) and over a serial console (any `fmt::Write`) | no / yes |
| `fusuma-cells-panel` | the text UI on a pixel panel through any renderer, one region a frame | yes |
| `fusuma-platform-mobile` | what every phone host shares: the surface lifecycle (a surface is made only with a window and the app in front, dropped the moment the system takes it), safe areas with the soft keyboard as an inset, the keyboard's show and hide once per change, back as cancel | yes |
| `fusuma-platform-mobile` | **scaffold** (not published): the shared phone lifecycle, insets and back, and per OS, behind the features `android`, `ios` and `linux`, touch and key translation, the shell and output rotation of Linux phones, and the `display(..)` conversions; the separate unpublished `examples/gallery-ios` now runs a UIKit simulator view | yes |
| `fusuma-platform-web` | the generic browser host (canvas, rAF, touch, IME, ARIA through `fusuma-access`); apps are on it | no |
| `fusuma-atlas` | the atlas types shared by fonts and icons | yes |
| `fusuma-doctor` | a tool: checks a machine's toolchain per target (checks are data) | no |
| `examples/gallery` (the one app), `examples/showcase*` (small `Program`, hosts: desktop, tui, web, esp, mobile) | the app and its hosts | `gallery`, `showcase` yes |

## Renderers

- [x] **sumie chip testing and raster API (A3/A4, `6831ce2`; widened `504465c`):** CI runs no-alloc library and array-only RGB565 tests, bare and with `fonts,icons`: 8,192 seeded scenes against a scalar reference and rounded, curved, stroked, gradient, clipped, blended and layered scenes against quantized RGBA8. An isolated no-alloc libFuzzer target runs in fuzz CI (364,903 cases in 31 s). The unused legacy public raster implementation was removed after caller checks. Quality gate and release workspace pass; sampled mutations and conversion bounds are in AUDIT; no hardware run.
- [x] `Renderer` contract with a conformance suite every backend passes; fuzzed
- [x] **The `Renderer` contract of `sumie` (S1)**: `Shape` (rect, a radius per corner, squircle, circle, pill), `Paint`,
  `Border`, `Affine`, and `fill_shape`, `stroke_shape`, `draw_elevation` (key and ambient shadow, the box cut out of its own
  shadow by an even-odd ring that winds against the box, so either fill rule cuts) and `transform` (whole moves by default,
  `Capabilities::transforms` and `squircle` say more), each with a default every backend takes; conformance cases for all,
  mutation-checked, fuzzed (`draw` ops 19, 20). The fuzzer found the Vello adapter's path clip rounding a box past
  `i32::MIN` (overflow): fixed with saturation, kept as a conformance case
- [x] **`sumie` S1** (`docs/plans/SUMIE.md`): the crate `sumie` holds the integer renderer (`raster/`, `cpu/`), generic over
  the pixel (`Pixel`: RGB565 and premultiplied RGBA8, `Frame32`); `fusuma-render-integer` re-exports it unchanged.
  `Backend::Sumie` (`backend = "sumie"`, `--renderer sumie`, `just showcase-sumie`) draws the desktop window at full
  resolution, held to its own full redraw and to Vello's page. Same pixels and speed on chips (a blur 4 % slower, a
  multiplied group 41 % faster), firmware 448 bytes smaller; CI builds it for thumbv6m, riscv32imc, riscv32imac, wasm32
- [x] **`sumie` S2, shadows** (`docs/plans/SUMIE.md`, ELEVATION 1): `draw_elevation` drawn natively (each shadow one
  pass, the box cut out of its own shadow by its coverage, no path clip), `draw_inner_shadow` (a default from four slabs
  of page; sumie in one pass), conformance `smooth_shadows` (fall-off monotonic, no step over 2/255; stacked boxes fail
  it), glow and inset cases; fuzzed. The fall-off is Vello's closed form in integers (`erf` table, superellipse
  corners, the narrow-box `delta` and scale), so `crates/sumie/tests/vello_oracle.rs` holds six shadows to Vello's
  `fill_blurred_rounded_rect` (mean under 1/255, no pixel over 8/255; worst mean 0.25) and to a true Gaussian worked
  out in `f64` (as near as Vello, within 0.1/255). The rows' ends are worked out once a shadow, so it is faster than
  before (300x200 blur 24: 51 to 44 us). A shadow reaches its blur past the box (was half), which is what
  `shadow_reach` already redraws. Unequal-radius casting already uses each corner; the cut-under and inner masks
  historically use the largest radius. The ENG-11 candidate and its required red/green, uniform-pixel, GPU, stack and
  timing checks are in `docs/plans/ENG-11-SHADOW.md`; they have not yet been validated.
- [x] **`sumie` S2, the filler** (`docs/plans/SUMIE.md`): exact area coverage (FreeType's and Vello's cells, in 1/256
  px), both fill rules, any number of edges with `alloc` (curves to 1/16 px, Wang's formula), strokes as one outline.
  Held to exact areas (300 polygons), to Vello (500 random scenes, mean 0.57/255) and to the true stroke (curves nearer
  it than Vello in every case measured); fuzz target `sumie_cpu`. Faster than the filler it replaced (blob 40 to 35
  us, tick 35 to 20); C6 firmware 19 KB larger
- [x] **Colour emoji in sumie** (`docs/plans/SUMIE.md` S2): COLR v0 and v1 glyphs worked out on the device's pixels,
  every paint of COLRv1 (Google's test font, 201 glyphs, within a mean of 0.76/255 of Vello); fallback fonts behind
  every role (`TextEngine::add_fallback`, `Options::fallback_fonts`). Bitmap emoji (CBDT, sbix) not yet
- [x] **sumie as fast as Vello on Cyberdeck** (`docs/plans/SUMIE.md` S2): 45.6 to 25.8 ms over its 62 gallery pages
  (Vello 24.6), the Fusuma design 17.8 against 25.1. A path clip skips its mask where it is opaque; the filler's room
  is kept by the renderer; the hatch strokes only what shows
- [x] **One renderer under one name**: `fusuma-render-integer` (a `pub use sumie::*`) and the `renderer-*` features
  are gone; `fusuma` has one feature, `sumie` (default), re-exported as `fusuma::sumie`, and sumie's features follow
  `fusuma`'s. `Backend` became `PixelFormat::{Rgb565, Rgba8}` (`pixels = "rgb565"` in `fusuma.toml`, `--pixels`, `just
  showcase-chip`): what used to be two renderers is sumie writing a panel's format or a window's. A board with a heap
  (ESP-IDF) gets sumie's heap room, and with the `text` feature text laid out at run time on RGB565; not run on
  hardware yet, built for RISC-V in the embedded matrix
- [x] **Vello removed: Fusuma draws with sumie only** (`docs/plans/SUMIE.md` S4, ahead of S3): the three Vello crates
  are gone, Vello lives on only as `crates/vello-oracle`, the reference sumie's tests compare with. `Backend` is
  `Integer` and `Sumie`; every host draws with sumie on the CPU (no GPU drawing until S3). The allocation tests pass on
  sumie (paths and clips kept in place or in reused room). The gallery in the Cyberdeck design is slower than it was on
  Vello (44 ms against 25 over 62 pages at 1024x600, measured on a busy machine); the Fusuma design is faster (19
  against 25)
- [ ] **`sumie` S3, the GPU engine** (`docs/plans/SUMIE.md`, `crates/sumie/src/gpu/`, feature `gpu`): `Gpu`
  implements `Renderer` on a `wgpu` texture, drawing what has a pipeline itself and the rest through the CPU engine
  (its coverage sent a byte a pixel, mixed on the GPU). On the GPU: boxes, rounded boxes, squircles, borders, every
  gradient, both shadows of a level, paths and glyphs as kept coverage, pictures (kept by id), clips by rounded boxes
  and by paths, and every layer (fade, blend, compose, mask, colour filter, blur, drop shadow, backdrop blur) with no
  read-back. Held to the CPU engine to the bit: `crates/sumie/tests/gpu.rs` (23 tests, conformance at two sizes) and
  every gallery page in both designs and themes (`fusuma-platform-desktop/tests/gpu_pages.rs`, worst mean 0.000/255,
  largest 1); new logic mutation-checked. Frames in a row over the gallery: Fusuma 19 ms against the CPU engine's 17,
  Cyberdeck 20 against 25; against Vello on the GPU (`vello-oracle/tests/gpu_pages.rs`) 13-15 against 32 and 20-22
  against 32. The desktop window draws on it with no read-back (`PixelFormat::Gpu`, picked by itself when built with
  `gpu`), the browser on WebGPU (`fusuma-platform-web` feature `gpu`, `nu scripts/web.nu build --gpu`; the home,
  Typography and Elevation pages equal the CPU picture, a scroll frame 0.68 ms against 1.11). A texture of the app's
  own is lent by id (`Gpu::set_texture`), read with no copy. A device that will not make the pipelines is
  `GpuError::Shaders`, so the host draws on the CPU. CI: a `GPU engine (lavapipe)` job (`scripts/ci/gpu.nu`) on
  GitHub and Gitea, green, and the Windows tests (WARP) green. Bit-exact needs a fixed blend that keeps a source of no
  whole level (Metal); lavapipe and WARP turn it into 8 bits first, measured by `tests/gpu_probe.rs` and the
  dispatch-only `GPU probe` workflow, and `Gpu::blends_exactly` tells which device is which: there the tests hold
  the engine to a mean under half a level (worst 0.25). `Gpu::new` reads `WGPU_BACKEND`, so lavapipe runs on a Mac
  too (SUMIE.md). Bicubic pictures are sampled on the GPU, bit-exact (eight words a column and row; the 64-bit sum
  split in two 32-bit parts). Shapes of their own (squircles, corners of their own, pills, circles) filled or stroked
  in a gradient go up as their edges and the gradient's colours, a tenth of the bytes, bit-exact: their coverage cut
  into wholly covered quads and edge masks, painted with the gradient's ramp or its table and steps (`shape_gradient`;
  a translucent gradient drawn by the CPU engine as a sprite was a level off where it rounded twice). Open: exact on
  every device (the blend in the shader); `draw_shader` runs a shader's WGSL (`Shader::wgsl`) when it has some. Colour glyphs (COLR) go up
  once, a word a pixel (coverage and opaque colour), kept in the atlas and mixed by the quad shader (paint 5):
  bit-exact on Google's COLRv1 test font in every clip and a faded layer, and drawn again they send a quad each
  instead of every pixel; one larger than a quarter of the atlas is mixed by the CPU engine. Bitmap emoji (CBDT, sbix)
  are not read yet at all (S2).
- [x] **`Sumie::auto` (S3):** `sumie` exposes an async GPU-first constructor with `gpu`, falling back to CPU RGBA8
  when GPU setup fails. Logs the chosen engine and any fallback reason at INFO; presentation stays with the host.
  Tests cover Metal selection, forced no-adapter fallback with a real CPU draw, and invalid dimensions.
- [x] **GPU lifecycle (audit A6)** (`819dcf9`): resize keeps the device, pipelines, fonts and lent textures while resetting the picture and drawing state. Device loss and uncaptured errors set a typed status and wake the host; desktop switches to CPU, and web replaces the WebGPU canvas and rebinds its pointer handlers. Metal regressions simulate destroyed devices and validation errors; 50 GPU tests, release workspace, wasm GPU clippy and the quality gate pass. Real window/browser recovery and host-branch mutations are not verified; details are in `plans/AUDIT.md`.
- [x] **Desktop hosted GPU surfaces:** the opt-in `run_with_gpu_surfaces` supplies a same-device render target and queue to the producer; Sumie composites it with clipping, widgets and overlays, without GPU readback or a CPU pixel upload. CPU surface callers are unchanged. GPU tests on the local Vulkan adapter cover a producer, resize, removal, clipping and dialogs; CPU-unavailable and producer errors are reported. Host presentations still copy the final frame on the GPU. True missing-adapter, live appearance, device-loss recovery and other GPU backends remain unverified.
- [x] **`sumie` S2, clips, transforms, shapes, gradients** (`docs/plans/SUMIE.md`): clips by a path and mask layers
  (`alloc`), blur layers on RGBA8; affine transforms (outlines mapped exactly, pictures through the inverse, held to the
  true polygon); squircles and boxes whose corners differ from a 1/256 px outline (held to the true superellipse), and
  their shadows per corner; `Direction::Angle` and `Direction::Sweep` gradients in the trait, drawn by sumie and Vello
  within 2/255 of each other. Fuzzing found two overflows (a curve's points near the ends of `i32`, a group's box after
  a far move), both fixed
- [x] Vello CPU and GPU through one adapter (`fusuma-render-vello-common`); the GPU one passes on a real GPU (AMD RX
  7800 XT, Vulkan) and matches the CPU one; tests skip without a GPU
- [x] Partial redraws: `vello_cpu` rasterises only the damaged area, in bands through one reused 128 KB buffer, pixel
  for pixel equal to a full render there (S3: a hover 127 -> 50 ms, a page about 450-1100 -> 265 ms with Vello)
- [x] Fixed: the Vello CPU scene piled up across partial frames, so the watch slowed down with use; each render now
  draws only new commands over the picture (a scroll step on the host 380-1670 us growing -> 120-160 us flat)
- [x] Pixel-shift scrolling (`shift_area`, `will_draw`): a container that only scrolled has its pixels moved and only
  the exposed strip drawn; 14 tests compare every scrolled frame with a full redraw. sumie's GPU shifts via a GPU
  scratch texture (`b473a84`), without read-back; Metal matches CPU on overlaps, translations, clips and edges.
  43 GPU tests, release workspace and quality gate pass. 18 shift mutants caught; two equivalent (disjoint usage
  flags combined by XOR rather than OR, and `>= 0` after a zero-offset return). A scratch texture is allocated per shift.
- [x] Renderer choice by SIMD with layered settings, a memory check and a logged reason (`fusuma-platform`)
- [x] **Smooth text on the integer renderer**: glyph atlases made at build time (4-bit coverage) blended into RGB565.
  Held to Vello: ink in the same place within a pixel, the amount within 11 %
- [x] **Smooth shapes on the integer renderer**: rounded rectangles, circles and borders from their coverage in integer
  maths, only the corner columns pixel by pixel; alpha fills, so the dialog scrim and the scrollbar fade show. Held to
  Vello: within 1.5 % of the ink pixel by pixel
- [x] Faster copy to the panel: a block of rows in one pass in the panel's byte order (S3: 16.8 -> 12.7 ms a full
  frame); per-stage timing in every driver step (`Timing`: input, draw, raster, present)
- [x] **Smooth strokes and filled paths on the integer renderer** (`fill.rs`, integer maths, no allocation): paths cut
  into 1/16 px edges, four samples a pixel row with exact horizontal coverage; strokes are quads, miter joins (Vello's
  limit of 4) and round caps, wound alike and filled non-zero so a translucent stroke is one layer. Held to Vello on a
  tick, a chevron, a slanted line, a triangle and a curve (ink within 4 %, pixels within 8 %)
- [x] **Images with alpha on the integer renderer**: each pixel mixed into the frame (`Blend::blend_colors`); held to
  Vello within 16 per channel (RGB565 keeps 5 or 6 bits)
- [x] **Pixel-shift scrolling on the integer renderer** (`Blend::shift_rows`, `Frame` moves the rows): the 14 scroll
  tests run on both renderers; on the S3 watch a scroll step went 88 -> 35 ms average (40 worst; the scripted `demo`
  firmware feature scrolls and taps with nobody touching)
- [x] **Several damage rectangles** (`Pieces`, up to four, joined when near or when full): `paint_frame` draws each
  apart, `App::frame_rects` and the embedded driver send each apart; Vello CPU is told each with `will_draw`. A test
  on both renderers and a driver test (two labels at the ends of a tall screen: 2 rectangles, under a quarter of the
  pixels of their bounding box)
- [x] The GPU backend drawing to a surface with no read-back (`GpuScene::present`, `from_device`): used by the web
  build; the desktop window still reads back
- [x] **A renderer that keeps no picture is drawn whole** (`Capabilities::retains_picture`, `a4cd8ce`): the GPU scene is
  reset every frame, so the gaps between damage pieces came out black. `paint_frame` draws everything for such a renderer.
  Xilem (`render_root.rs`: `TODO - Handle invalidation regions`, `paint.rs`: `TODO - Handle damage regions`, issue 789)
  and Iced's wgpu path (`present` renders everything) do the same; only the CPU paths use damage
- [x] **Desktop CPU path: buffer age and `present_with_damage`** (`fusuma-platform-desktop/src/present.rs`, as in Iced's
  `vello_cpu` compositor): the window system hands out reused buffers each with an age; `History` keeps the damage of the
  last eight presents, a buffer of age `n` is given the union of the last `n` (age 0 or older than the history: all), and the
  window system is told this present's rectangle alone. Before, the whole picture was copied and presented every frame. A
  three-buffer swap-chain test checks every buffer equals the picture after every step
- [x] **A persistent GPU target** (`GpuScene`): the picture lives in the scene's own texture, a frame draws only the new
  commands over it (`TargetInit::SrcOver`, the same rule the CPU scene follows: the scene is emptied after each render and
  keeps its transform, paint and open clips), the damage rectangles narrow what is copied back to the CPU, and a scroll moves
  the rows with a texture copy (`shift`, through a scratch texture: a texture cannot be copied onto itself) so only the strip
  that came in is drawn. `retains_picture` is true again for the GPU: the whole-screen redraw is gone, and with it the
  `changed` workaround. Before, I wrote that `vello_gpu` has no load operation: it has (`RenderOptions::target_init`). Tests:
  a partial frame equals the whole picture, a translucent fill is drawn once, a shift down and up equals a redraw, GPU against
  CPU after page changes, a close of a dialog, and 12 wheel turns across four pages
- [x] **Web and a GPU swap chain need no buffer age**: because the scene keeps the picture, `present` copies the whole texture
  into the swap chain image (on the GPU) and the toolkit draws only what changed. A surface that has no age (`wgpu`, a canvas)
  is therefore never partly stale; the desktop CPU window keeps the age history, because there the buffer is the picture
- [x] **A layer plan** (`LayerPlan`, `Tree::layers`, `App::layers`, `Shell::layers`; the idea is Xilem's `VisualLayerPlan`,
  back-to-front layers with external placeholders the host fills): `Ui`, then for each surface `Surface(id)` and, when the app
  put something inside it, `Over(id)`. `host_surface(id).size(..).over((children))` is a surface whose children are laid out as
  a column over what the host shows (a player's controls, a caption), **and a surface may hold another**: the inner one comes
  after the outer one and what is over it. A `Layer` has the node's whole `rect` (a half-hidden video is not squeezed) and
  `visible`, cut to the screen and to the scrolling lists it is in; the host draws only inside `visible`. A host that fills
  surfaces says so (`App::host_surfaces`): the interface pass leaves the inside of a surface out, the host goes through the plan
  (`Canvas::frame_with`): it fills a surface the frame drew around or over (or that lies under one just filled), draws what is
  over it (`paint_over(id)`), and last draws **dialogs, menus, toasts and a drag again over every place it filled**
  (`paint_overlays`): the host's pixels covered them, and before this an open dialog over a video vanished under it. Each step
  is limited to the places that were refilled, so a translucent control is not drawn twice over a surface that was not
  (the first version used the union of all of them).
- [x] **A GPU texture for a surface, with no copy through the CPU** (`Surfaces::textures`, `TextureTarget`,
  `GpuScene::fill_texture`, `Backend::draw_source`): the host is given the device and queue the window draws with and a
  texture the scene owns for that surface (`TextureTarget::texture(w, h)`, kept between frames), writes its frame into it on
  the GPU, and the scene stretches it over the surface in the same render. The texture is the scene's on purpose: `wgpu`
  cannot tell a texture of another device or instance from a good one and panics inside the renderer, so a foreign one cannot
  be handed over. The pixel `FillSurface` stays for the CPU backend and as the fallback
- [x] **Surfaces inside dialogs are above them** (`Layer::above`, `Tree::paint_topmost`): the plan lists them after the others;
  the host redraws the dialogs over what it filled, fills these, and redraws toasts and a drag over them
- [x] **A failed GPU render loses nothing**: the render is tried again on a fresh renderer, and when that fails too the frame's
  commands, moves and damage are kept and drawn with the next frame (up to three failures in a row, then given up: a lost
  device does not come back); past that the scene says so (`GpuScene::take_lost`) and the window asks the app to draw
  everything again (`App::redraw_all`)
- [x] **Two surfaces that overlap are not dimmed twice**: the host redraws dialogs and toasts over each filled place cut by
  the places before it
- [ ] A `Retained | Full` capability in place of the boolean, if a third kind of renderer needs it (not Iced's `Hinted`: neither
  source needs it)
- [x] **Audit of the renderer layer** (all five crates): line coverage 96.8 % (`cargo llvm-cov`: integer 96 to 99 %, vello-cpu 99 %,
  vello-common 90 %, the rest is the GPU-only paths), 0 missing docs, no TODOs, the READMEs brought up to date, **the draw fuzz
  target now also runs the one-bit frame** and found two real bugs, both fixed with a regression test that was seen to fail
  without the fix: a picture read inside an open clip left the Vello CPU scene without its clip, so the `restore` panicked
  (`open_clips`), and a path with points near the ends of `i32` overflowed the integer renderer's crossing maths (`crossing`, in
  `i128` when needed). `MonoFrame` is checked against the colour frame (exact for hard edges, within 8 to 15 % of the inked
  pixels for smooth ones), since the conformance suite compares colours and one bit has two
- [x] **Fuzzing covers the newer code**: `ui` now builds and drives flows, grids, charts, gauges, spinners, splitters, images, text areas,
  bottom sheets, drags and right-to-left; new targets `dates` (calendar and time arithmetic, the page window) and `eink` (the
  planner, byte regions, packing, one-bit drawing with its padding). They found five overflows in the first minutes (a bottom sheet
  at the edge of the range, a drag grab offset, a bar chart with more samples than pixels, and boxes near the ends of `i32` in the
  chart, gauge, spinner and splitter), all fixed with a test; each target ran clean for 8 more minutes afterwards
- [x] **The integer renderer draws the effects itself** (it used the strips and stacked boxes every backend can fall back on, and
  said `effects: false`): a gradient has a colour for every row or column and smooth round corners; a shadow is one pass with
  the alpha of each pixel worked out (the product of a smooth step along x and along y, the corner's circle where that leaves
  less; it reaches `blur / 2` past its box, as the toolkit expects), no stack of twelve translucent boxes; and a group can be
  faded as one (`Renderer::push_layer` / `pop_layer`, `Capabilities::layers`) where the renderer was given room for it
  (`Embedded::with_layers(target, store)`: a `u16` per pixel of the group's area, none by default, so a chip pays nothing).
  The layer keeps the picture under the group and mixes it back, so nothing else in the renderer knows about layers. In the
  conformance suite, mutation-checked, fuzzed (`draw`: 570 000 inputs; it found two crashes in the new shadow, an overflow for
  a box far off the screen and a shadow all beside the clip, both regression tests now).
- [x] **Sparse strips in the path filler, and a mix without a branch or a division.** Vello's idea, not its code: a row of a
  filled outline is its two edges with a coverage per pixel and a length in between. The crossings of a row are worked out once
  (they were worked out again for every 256 columns, over all edges), only the edges that reach the row are looked at, and a row
  with one stretch emits its inside as one run with no coverage worked out at all (`fill::Run`). `mix565` has no branch and
  divides by a shift, so a row of it is worked several pixels at a time where the processor can (the compiler does it: `unsafe`
  stays forbidden) and `Blend::blend_span` mixes a run at one alpha without a row of alphas. Same pixels as before (the
  checksums of `tests/speed.rs` did not change, and a test holds the short way to the long one on 800 random polygons). On the
  host, 480 x 480, best of five: a 360 px blob 218 to 40 us, the same translucent 305 to 50, a 12 px stroke 96 to 35, a
  translucent 400 x 400 box 199 to 20, with round corners 247 to 75, a blurred shadow 986 to 62.
- [x] **Groups on Vello, and the first user.** `push_layer` is a Vello layer with an opacity on both Vello backends
  (`Scene::push_group` in the adapter, `Capabilities::layers` true). Vello ends clips and layers strictly in order and does not
  render with a layer open, and the trait promises neither, so the adapter keeps the order: a `restore` ends a layer begun
  inside it, a `pop_layer` ends the clips begun inside it, and a picture read in the middle of a group closes it and begins it
  again (tests for each, mutation-checked; the `draw` fuzzer mixes them at random on both backends). A toast coming in or going
  out is the first to use it: box, border, text and shadow fade as one picture, where each colour was faded and the shadow
  showed through the box (a test holds every pixel of the box to the page and the whole toast mixed by the one alpha).
- [ ] **Known gaps in the layer** (checked against the code on 2026-12-05; blur of what is under a box, shaders, node fades and path clips
  on Vello came since and are ticked under *Effects and shaders* and below): the integer renderer (no allocator, no mask) clips to a rectangle or a rounded
  rectangle only, on purpose: a path clip there would need a per-pixel mask or a bounded edge list, which no chip target has room for (`clip_path` answers `false` there, so a cut or scooped box is clipped to its bounds) and holds no mask or blur
  layer; Vello GPU has no mask layer; the phone hosts cannot pick the integer renderer (the desktop window can, with its `integer`
  feature: `just showcase-integer`); the GPU backend is not fuzzed (no GPU in CI)
- [x] **Rounded clips** (`Renderer::clip_rounded(rect, radius)`; the default method is `clip`, so a backend that cannot still
  works). Vello (CPU and GPU): a clip path on the scene (`Scene::push_rounded_clip`; clips still open when the picture is read are
  pushed again with their radius). Integer renderer: the state holds up to two rounded rectangles beside the bounding clip (a third is
  only a rectangle; `ROUNDS`), and every place that writes pixels goes through them: spans and blends multiply their alpha by the
  corner's coverage (`clip_cover`, `mask_alpha`; the middle of a row, where the edge is straight, is not looked at pixel by pixel), images and
  gradients through `blend_colors_in`, `clear` as spans, the bitmap font (solid pixels) through a `Masked` target that keeps the
  pixels at least half inside, and a target that cannot blend gets the same hard edge. A faded layer (`pop_layer`) is not masked, it only
  puts back what was under the group, which is what the clip left alone. No allocation, no `unsafe`; with no rounded clip the cost is one
  `is_none` per row (checksums of the old speed cases unchanged). In the shared suite (fills, circle, clear, path, stroke, image,
  both gradients, narrowed by a rectangle either way, two deep, square corner, restore, translation, radius past half), six tests on the
  integer renderer (like Vello's ink, translucent, two deep, one bit a pixel, no blend, a layer, text and picture), the `draw` fuzzer and
  a speed case. All mutation-checked. Not done: a third rounded clip (a path clip is done, see below). **Scroll boxes now clip
  to their round corners** (`paint.rs`; test `a_rounded_scroll_box_cuts_its_rows_at_its_round_corners`, mutation-checked).
- [x] **Dashed strokes** (`Renderer::stroke_path_dashed(path, width, Dash::new(on, off).from(phase), color)`): one default method for every
  backend, in `fusuma_render::dash`. The path is walked (curves cut into 8 or 12 pieces, points rounded to pixels), the pattern starts
  again with each sub-path, and each dash is stroked through `stroke_path` (so Vello and the integer renderer draw the same dashes and none
  carries code of its own; no allocation, at most 16 points to a stroke because the integer renderer holds 160 edges, a longer dash goes on
  as a second stroke from where the first ended). Lengths are along the centre; the ends are the stroke's round caps, so keep the gap wider
  than the width. A path is cut off after 2048 dashes (the same on every backend), so a path across the `i32` range with a pattern of one
  pixel ends. In the shared suite (dashes and gaps, phase, no gap, no dash, sub-paths, a corner), two tests on the integer renderer (a dash
  over the stroke limit has no seam; the huge path ends in time), the `draw` fuzzer, and a case in the speed test; the checksums of the old
  cases did not change. All mutation-checked.
- [x] **An image at any size** (`Renderer::draw_image_in(image, rect)`): each pixel of the rectangle shows the pixel of the image under
  its middle (`fusuma_render::source_of`, and `shown_at` the other way round; nearest neighbour, nothing smoothed), so every backend
  shows the same picture. The trait draws a rectangle for each pixel of the image, which any backend can do and costs what the
  image has, not what the rectangle has; the integer renderer goes row by row inside the clip with no sum at an image's own size,
  and Vello stretches the paint. In the shared suite (three times as big, wide, tall, smaller, clipped and moved, off the surface)
  on the three backends, and a test holds the trait's rectangles to the renderer's own picture pixel for pixel. The `draw` fuzzer
  scales to any rectangle. A custom widget has it (`Canvas::draw_image_in`); the `image` widget has a fit
  (next item).
- [x] **An image fills its box as its fit says** (`Fit::Own`, `Fill`, `Contain`, `Cover`; `Tree::set_image_fit`, `image(..).fit(..)`
  in a view). `Fit::place(w, h, box)` in `fusuma-render` says where the picture is drawn: in the middle, with its shape kept
  for `Contain` and `Cover` (the other side to the nearest pixel, never nothing), and the widget cuts it to the box. At its own
  size it is drawn as before (no scaling), so pictures that had no fit are the same pixels. In cells each cell shows the pixel
  the same rule gives it. The fit is one byte in `Kind::Image` (a node and `Kind` are as big as they were) and changing it
  asks for a paint, not a layout: the box is what the style says. Tests: the placing (shapes, a thin picture, sizes at the
  limit, where a first version went wrong: the middle of a side over `i64` was on the wrong side), pixels on the integer
  renderer for the four fits, cells, the view; mutation-checked 17 of 17. The `ui` fuzzer gives images any box and every fit
  (79 626 runs in 60 s).
  **A place other than the middle** (`Anchor { x, y }` of `Along::{Start, Middle, End}`, `Fit::place_at`, `Tree::set_image_anchor`,
  `image(..).anchor(..)`; `Anchor::CENTER` is the default and `Fit::place` is `place_at` with it, so old pictures are the same
  pixels): room left over is at the other side, and a picture that reaches outside shows its start, middle or end. Cells follow it.
  Tests: the placing, pixels on the integer renderer, cells, the view (built and rebuilt); mutation-checked 7 of 7 (one no-op
  mutant dropped); the `ui` fuzzer gives images every place.
  **A box from one side** done: `image(..).wide(w)` / `.high(h)` give one side and the other follows the picture's shape (the style's `aspect`; box model; test, 4 mutants killed). **Smoothing** done: `Image::smooth(true)` (bilinear when scaled; `Image::smoothed` is the shared rule, alpha-weighted, edges go on): the integer renderer uses it (205 us against 27 us for a 240x120 box), Vello asks for `ImageQuality::Medium`, the trait default stays nearest; conformance case on all three, 8 + 2 mutants killed, fuzzed. Not done: (the `image` widget now has `smooth`, see "The `image` widget smooths").
  A place in lengths or percents rather than start/middle/end.
- [x] **A gradient across is copied where nothing is mixed.** 76 us for 400 x 400 was 2.5 times one going down, because every
  pixel went through the mix. Columns that hide what is under them, on rows with a straight edge, are copied (`Blend::put_colors`;
  a target without it mixes at full strength, which is the same pixels): 46 us, the same checksum.
- [x] **Vello CPU multithreading** (`fusuma-render-vello-cpu/multithreading`, facade `multithreading`; `CpuScene::with_threads(w, h, n)`, default one fewer than the cores, at most 8). The partial render path uses the threads too. A complex 1 024 x 768 scene (400 boxes, 200 circles, gradient, shadows, 60 paths) renders whole in 1 842 us on one thread and 685 us on four; a 120 x 80 change 98 us against 72 us (`complex_scene_with_and_without_worker_threads`, run by hand with `--ignored`). Found on the way: the multithreaded context panics unless it is flushed after the last command, and ending open groups before a render is one: `render_frame` now flushes after `close_open` (the whole lib suite passes with the feature, `cargo test -p fusuma-render-vello-cpu --features multithreading`). Not in CI yet. The GPU renderer reads nothing back for this benchmark and is not measured.
- [x] **GPU benchmark without read-back:** `fusuma_render::conformance::complex_scene` (the busy 1 024 x 768 picture, now shared) on Vello GPU: 1.0-1.1 ms to record and hand to a texture with `present`, 1.35-2.0 ms until the GPU has finished, 1.3-2.0 ms drawn and read back to the CPU (Apple GPU, unified memory: the read-back adds little here; a discrete GPU would show more). `complex_scene_on_the_gpu_with_and_without_reading_back`, run by hand with `--ignored`. The CPU benchmark was the same scene (1.8 ms one thread, 0.7 ms four).

## Text and fonts

- [x] Parley layout (`fusuma-text`, one line, cached) drawn by Vello's glyph runs, on the desktop, the P4 and the S3
- [x] **Font families as data**: `fusuma-fonts/fonts/catalog.toml` lists ten OFL families (Inter, Roboto, Atkinson
  Hyperlegible Next, IBM Plex Sans, Noto Sans and their monos), each a cargo feature, and five presets (`fusuma`,
  `material`, `legible`, `plex`, `noto`). `[fonts]` in `fusuma.toml` picks among the linked ones (`FontSet::choose`);
  every renderer takes the same `FontSet`. `just fonts-fetch` fetches, instances and subsets a family
- [x] **Icons drawn like text**: `Tree::icon`, `TextRole::Icon`; an icon fills a square on both renderers
- [x] Atlas sizes from `[fonts] sizes` (read at build time through `FUSUMA_SETTINGS`); the watch firmware asks for its
  theme's 15, 20, 24 and 30
- [x] Wrapped labels and a multi-line text view (see Toolkit)
- [x] **Kerning in the atlases**: each face's GPOS `kern` pairs among the printable ASCII (Inter: about 1,050 pairs,
  6 KB a face) read at build time, applied when measuring and drawing; five lines of Inter at 10, 15 and 20 px are
  now exactly as wide as Vello's (2 to 5 px narrower than the sum of advances)
- [ ] Sizes other than those built
- [ ] System fonts through Fontique on desktop and phone; Greek and Cyrillic subsets as an option
- [x] **`fusuma-icons`**: every Lucide icon (2431, lucide-static 1.80.0) as a typed `Icon` enum (`Icon::ArrowLeft`, `name()`,
  `glyph()`, `from_name`, `from_glyph`), in its own crate with no dependency on the fonts, which keep text only. Widgets take an
  `Icon`. Offered four ways: the font (TTF, WOFF, WOFF2), each icon as an SVG (`svg`), as Rust (`paths`/`paths-used`:
  `Icon::shapes()`, cubic Bézier paths in 1/64 of the 24-unit grid, arcs and circles cut at build time from
  `data/svg.txt`), and typed. Vello draws the font; the integer renderer strokes the shapes (`icon.rs`: round joins and caps, any
  size, same maths as other paths), every icon with `icons-all` or the toolkit's and `[icons] used` with `icons`. Every one of
  the 2431 is drawn at three sizes on both renderers in a test (mean overlap with Vello 0.85). The showcase has an Icons page
  (search, pages). Generated by `nu scripts/icons.nu fetch`. Material Symbols and Phosphor are gone
- [x] **Elevation** (`Elevation::{Flat, Raised, Lifted}` on a box, `ElevationStyle::{Off, Sheets, Blur}` on the theme): how high a
  box sits is the app's, how that looks is the theme's. Sheets are stacked paper edges (hard 1 px lines, every renderer, e-paper
  too), blur is a soft shadow (a renderer without alpha falls back to sheets), off draws nothing. A lifted box keeps room for
  what is under it (`Elevation::margin`, 5 or 10 px on every side, part of `Style::pad`), so a redraw of the box repaints its
  shadow. Dialogs, menus and toasts use it when the theme's style is not Off. `elevated(level, children)` is the sheet as a
  component; the fusuma design draws sheets and no lattice, Cyberdeck stays flat; the showcase switches the style live
  (Foundations)
- [x] **Segmented bar, sprite and tile** (from the agent dashboard screenshots): `segments(permille).count(n)` is a bar of ticks lit to a
  level (a node kind, drawn in cells too); `sprite(art)` is pixel art as ASCII rows in the theme's colours (`#` text, `o` main
  action, `i s w d` the tones, `b` strong border), drawn a whole number of times as large as its box allows, in cells as
  half blocks; `tile(art, title, state, active, width)` is a card of both. The showcase has them on Progress and Components
  and three Examples pages built from them (Agent grid, Agent detail, Agent watch), in both designs
- [x] **Filled icons**: Lucide has no filled set, so a filled icon is made from its shapes (`Icon::glyph_filled()`, a character
  the font does not have; `Shapes::parts()` says what each shape is). Closed shapes are filled; shapes lying inside one (a
  door, the `i` of info, a gear's hub) are cut out in the colour behind (`TextStyle::knockout`); without that colour an icon
  with such details stays an outline rather than a blob. Both renderers, held against each other in a test over all 2431.
  Widgets: `icon(..).filled(true)`, `button(..).icon_filled(true)`, and the chosen tab and list item are filled by
  themselves. The showcase has the Outline and Filled switch on the Icons page and both rows on Foundations
- [x] The text field: drag and word selection, undo, a placeholder, longer text (a feature)
- [x] **The text field: caret and selection from Parley's clusters.** `Renderer`/`Measure` got `caret_x`, `index_at` and `selection_spans` (default: the width of the text before, so the bitmap font and the text UI are as they were); the vector text of the Vello renderers answers from `TextEngine::{caret_x, index_at, selection_spans}` (Parley's `Cursor` and `Selection`), so in right-to-left text the caret walks left, a press finds the nearest cluster, and a selection across a change of direction is several stretches. The field and the text area use them for the caret, the press and the selection. 9 tests; 11 mutants, 4 survived as equivalent and were removed as dead code (clamps Parley does itself). **Not done:** a font with Hebrew, Arabic or Indic letters is not bundled (the order and the caret are right with any font, the letters come out as the missing glyph without one; an app registers its own); the preedit is still put in at the cursor as a prefix; the arrow keys still move by logical characters (not visually).
- [x] **The bitmap font is Latin-1** (`fusuma_render::bitmap`, shared by the integer and Vello backends: `é ü ñ ß £ ¿` draw as themselves,
  checked by the conformance suite); with `bitmap-extended` a character that is not in it comes from ISO 8859-16 (Romanian `ș ț ă`,
  Polish, Hungarian), 8859-2, 8859-5 (Cyrillic) or 8859-7 (Greek), **one character at a time** (a text is cut into runs of one font; every
  font of a size is as wide as the others, so a text is as wide as it has characters). About 100 KB of flash more, which is why it is a
  feature. Anything else (CJK, Arabic, Hindi) is still a `?` there: those need the vector text

## Theming

- [x] `Theme` (colours, spacing, radii, text sizes, fonts, sizes, motion) with a dark and a light default; every
  widget reads only from it; `Theme::scaled(percent)` for the display scale
- [x] **Palettes and accents**: 27 for dark and light, in two families. Fusuma design: washi (the default) with indigo,
  matcha, kincha and sakura accents, and fusuma (the old blue), forest, ocean, petrol, violet, ember, graphite, rose,
  amber, mint, sky, indigo, slate, crimson, lime. Cyberdeck design: cyberdeck (vermilion), orange, cyan, lime, magenta,
  amber, violet. Any palette's main action goes on any other; `[theme]` in `fusuma.toml`, switched at run time. Every
  combination keeps the contrast rules (text 7:1, muted 4.5:1, text on the main action 4.5:1, the main action 3:1 on the page)
- [x] **More components, from the Dodai gpui set and Material 3** (`crates/fusuma/src/reactive/more.rs`, the **Bars** page of
  the showcase): `top_bar`, `toolbar`, `form_field` (a hint that becomes an error in the same line), `key_value`,
  `icon_badge` (a count, `99+` above 99), `fab`, `split_button`, `search_bar`, `avatar_group` (initials and `+n`),
  `navigation_bar` and `navigation_rail` (one place), `toggle_group` and `chip_group` (any number on, buttons, so a press
  never clears the others as list rows would), `button_group` (actions). Built from the views that exist: no new node kind.
  `Tree::is_primary` reads a button's variant. Tests: `crates/fusuma/tests/reactive_more.rs` (messages, one-of or any-of,
  the count, the avatars, no allocation on an unchanged pass).
  - Open, from the same lists: a tooltip, popover and hover card (they need an overlay layer that is not a dialog), a
    context menu, a command palette, an OTP input, a colour picker, a date range picker, an indeterminate bar, a side
    sheet and drawer, a markdown and a code block, a stopwatch and a timer.
- [x] **Two designs** (`Design`, `Palette::design()`, `Theme::FUSUMA`, `Theme::CYBERDECK`). Each is a module with its
  palette, theme, `Decor` and hooks, apart from the widgets; the showcase's theme dropdown has a Fusuma / Cyberdeck row
  and shows the palettes of the one that is on.
  - **Fusuma** (`crates/fusuma-ui/src/fusuma.rs`): sumi ink (warm near-black) and washi paper (warm off-white), vermilion
    `#C8372D` as the one accent (lifted in dark mode; the error red is pinker so it is not mistaken for it), radii 2/3/4,
    no shadow, thin outlines, a 1 px lattice line 4 px inside cards and dialogs, a 4 px seal bar on the chosen row, an
    accent underline under the chosen tab, proportional sans. `Decor::lattice` and `Decor::bar` are the new tokens.
  - **Cyberdeck** (`cyberdeck.rs`): near-black, mono text, 1 px outlines, radii 0/2/3, no shadow; corner ticks, a hatch on
    the chosen row or tab, a dotted track, a progress bar round the frame; the first accent is vermilion (the orange is
    `cyberdeck-orange`). On a reflective glass hatch and dots become solid fills and the lines stay.
  - Open: whether Cyberdeck becomes the default on embedded, TUI and console; a per-board `design` setting; a body-font
    choice (mono or sans) for Cyberdeck; a sliding-door page transition for Fusuma.
- [x] **Design files** (`design/`, `docs/DESIGN.md`): W3C tokens and a written spec per system (cyberdeck, fusuma) and per palette (27) generated
  from `Theme` and `Palette`, and an OpenPencil/Figma `.fig` bound to them (a Foundations and a Controls page per design, a Palettes page); the workspace tests fail when they are stale
- [x] **Component spec first** (`design/components.toml`, `docs/DESIGN.md`): the catalog of every exported component (105 and 13 helpers) with group, kind, tokens, look and gallery page; the test `design_catalog` holds the code to it (an exported function with no entry, an entry the toolkit lacks, a token a system lacks, a missing page, a drawn component the gallery never calls: each fails, mutation-checked); `design.nu verify` fails when the `.fig` lacks a card (a Components page per system). Also fixed `design.nu verify`, which had been failing against OpenPencil CLI 0.18 (the shape of `variables` and `find` changed)
  - [x] 30 components (buttons, items, surfaces, tones, fields, controls, tracks) have a `sketch` and `states` in the catalog; the sheet draws every state bound to the variables; `verify` and the test hold them
  - [x] Polish round: the tree row's fold button is a ghost one; the timeline's rule joins the events (items stretch); `Chart::fill(height)` makes a chart as wide as its card (Data page); tests for each (the rule's one survives: a fixed 20 px equals the stretch at today's font sizes)
  - [x] Theme-aware nested sizing (`e04f756`): `Cx` and themed `Host` syncs carry the active theme; stat cards, their tags, alerts, banners, empty states, snackbars and OTP use theme dimensions. Theme/density/scale changes revisit `lazy` and `memo` once; unchanged keys and theme still skip. OTP size and gap overrides remain available. Featureless gallery builds and adds the heading's top inset without box-model. P7 in `docs/plans/POLISH.md` tracks 38 other literal lines individually guarded as legacy debt.
  - [x] Material 3 baseline theme (`8949ee5`): selectable palette and design, generated shape/size/state/elevation tokens, 40 px comfortable buttons with separate 48 px hit target, 56 px fields, and content-color state layers. Surface roles are selected independently of elevation; no deprecated primary tint. Buttons, Controls, List and Navigation renders are inspected in both modes and densities. Full M3 typography is **not** implemented: 15 tuples in TOML are reference only; Inter Regular/Bold line-height approximation is used. Independent glyph size/line height, weight 500 and tracking (including optional Roboto Medium) are POLISH M2b for 0.4.
  - [ ] **From Dodai, still missing** (reference: `dodai-ui/dist/design/components.json`, `docs/COMPONENTS.md`; drawn in the Fusuma and Cyberdeck designs): context menu, and the chart kinds waterfall, funnel, candlestick, treemap (heat map, donut, pie, radar, gauge, scatter exist). Done: `code_block`, tag field, OTP input, range slider, swatch picker, file drop, command palette, side sheet, markdown, tooltip, rich tooltip, number stepper, navigation drawer.
  - [x] Split view sits in a fixed-height box (gallery); chart text is 12 px (`FONT`), only small in a downscaled sheet
  - [ ] Polish still to do from the page audit: Select card is tiny next to its row, Foundations and Pickers leave a tall empty card area
  - [ ] Sketches for the other drawn components (tabs bar, pickers, charts, avatars...), and a pixel comparison of the gallery with the sheet
- [x] Material-style scrollbar: hidden at rest, shown while content moves, faded after 300 ms over 250 ms
- [x] Per-widget style hooks (`Hooks`)
- [ ] `dodai-fusuma` in `dodai-ui`: a first adapter exists on an unpushed local branch there; waits for that repo's
  facade work. A Fusuma target for `dodai-gen` would keep adapters in step
- [ ] One source for motion: `fusuma-anim` (fixed point) and `dodai-core::motion` (`f32`) do the same job; map the
  theme's motion tokens onto `fusuma-anim`
- [x] **Corner shapes** (`fusuma-render/src/corners.rs`, `Theme::corner_style`): a box's corners are round (a quarter circle), cut off (`Chamfer`, the cyberpunk panel) or scooped out (`Scoop`, a ticket), on any of the four (`CornerSet`: `ALL`, `DIAGONAL`, `TOP`, `TOP_LEFT`, ...), at the size of the radius (the leg of a cut). `CornerStyle::{ROUND, CUT, CYBER, TICKET, SQUARE}.of(size)` gives `Corners` with `fill`, `stroke` (a border inside the edge: one even-odd path of the outline and the outline a width smaller), `clip` and `within` (what takes only a radius: a gradient, a frosted backdrop). A box with four round corners still goes to `fill_rect` with a radius, so nothing that was drawn changes; the rest are paths, so no backend needs to know. A theme has the style (`Theme::corners(radius)`, `with_corner_style`, `with_roundness(permille)`, `shaped_corners`), it is a field of `design/systems/<id>.toml` (`[corner] kind, set`), so the generated Rust, the tokens (`corner/kind`, `corner/set`) and the spec carry it. Fusuma stays round (2/3/4); Cyberdeck cuts the top right and bottom left (radii 4/8/12) and draws no tick at a cut corner. Gallery: a Shape page (kind, which corners, size, on swatches and widgets). Conformance on the integer, Vello CPU and Vello GPU renderers (the integer one clips a cut to the box: it holds no path clip). **Not done:** a per-widget override (the style is the design's), the cut drawn in the `.fig` (it draws radii), corner ticks that follow a round corner, a different shape for each of the four.

## Toolkit

Design (ideas from Masonry, our own names): a retained tree that keeps widget state, passes over it (events, update,
animation, paint), invalidation flags that travel to the root, pointer capture and bubbling, actions queued out of
the tree. On a chip the tree is a fixed arena with the widgets as a closed enum.

- [x] `Tree<N>` with generation-checked handles; layout (`Content`, `Fixed`, `Fill(weight)`, padding, gap, cross
  alignment); events, update, animation and paint passes; a node is 184 bytes (a budget test keeps it from growing; the aim
  is 128), so a 32-widget tree is about 6 KB; fuzzed
- [x] Widgets: label, icon, button, checkbox, radio, switch, slider, progress bar, list item, text field (one line,
  IME and clipboard on the desktop), row, column, spacer, scroll container, dialog
- [x] Focus and keyboard (Tab, arrows, Enter, Escape)
- [x] Desktop `App::shortcut` receives modifier-aware logical keys and repeat, with a default unhandled path; editable focus and IME composition retain priority. Tested through the desktop key routing seam; native keyboard, IME and non-desktop hosts are not verified.
- [x] Dirty-region painting: changes record what they touch, a property test proves the damage covers every changed
  pixel and that redrawing it equals a full redraw; fuzzed
- [x] Scroll physics: rubber band, fling with friction, bounce, take-over by wheel, keys and code; in real time on
  slow frames
- [x] Dialog: modal, centred, a scrim where the renderer blends, focus moves in and back, `Dismissed` on a press
  outside or Escape; nested dialogs
- [x] Screen shape (`Rect`, `Rounded`, `Circle`) with safe insets; size classes in the showcase (watch, phone,
  tablet, desktop by logical width)
- [x] **Icons in buttons, list items and tabs** (`button_with_icon`, `list_item_with_icon`, `tab`): the icon is sized and
  placed with the text; tests count the width it adds and look for its ink
- [x] **Tabs** (`tab_bar`, `tab`: a group like list items, `Selected`, a bar under the chosen one), **menus** (`menu`,
  `open_menu`: a popover that hangs below its button or above it, keeps on screen, closes itself on a row or a press
  outside, no dimming layer), **toasts** (`toast`, `show_toast`: out of the flow, over dialogs, fades and slides in and
  out; the picture after it is gone equals the page)
- [x] **Gestures**: `set_long_press` (500 ms, `LongPressed`) and `set_swipe` (`Swiped(dir)` at 40 px, mostly along
  one axis), opt in; the press then ends without a click and a scroll under it lets go
- [x] **Layout only what changed**: a node whose subtree did not change keeps its size (a test counts the measurements:
  one label changed, one measure), and a scroll only places its children (0 measures); a test compares 80 random
  changes with a layout from scratch. Watch, a scripted run: see the table above
- [x] **Wrapped text**: `paragraph`, `paragraph_static`, `text_view`; words, newlines and over-wide words, with the
  renderer's own measuring (Parley on Vello, atlases on the integer renderer, not Parley's own line breaking)
- [x] **Text field**: drag and double-click (word) selection, Ctrl+arrows by word, undo and redo (four steps, typing
  and deleting grouped), a placeholder, and 250 bytes with the `long-text` feature (64 otherwise: every node takes the
  room of the biggest)
- [x] **Animation in widgets**: dialogs fade the screen and slide in and out (`shown`), pages slide in and out
  (`slide_in`, `slide_out`, `Exited`, a node `shift` that only re-places), toasts; `MotionBudget` (`Full`,
  `Reduced`, `Off`) on the theme, and the showcase's watch uses `Reduced`
- [x] **Size classes and screen shape in the toolkit**: `Class`, `Screen` (size, scale, shape, `class()`,
  `safe_bounds()`, `theme()`)
- [x] **Virtual lists** (`virtual_list`, `virtual_window`): 300 rows in 11 nodes, the picture at any offset equal to
  the real list's, through drag and fling
- [x] **A semantic tree** (`semantics`, `semantic`: role, name, state, value, rectangle, depth, focus; closed dialogs
  and hidden toasts left out)
- [x] **Building blocks** (`card`, `divider`, `section`, `badge`, `avatar`, `stepper`, in `blocks.rs`): arrangements of
  the basic widgets, no new node kinds; new `Surface::Border`, `Surface::Primary` (text on it is drawn in `on_primary`)
  and `Round::Full` (pill or circle). The showcase has a new **Examples** page made of them (it opens on **Foundations**: colours, corners and type, drawn from the theme), and the palette tile
  on the watch gets a row of its own now that there are many pages
- [x] **Style hooks** on the theme (`Hooks`: button, surface, item, tab, panel), each a function that takes the place
  of the default; a test draws with all five
- [x] **Accessibility with AccessKit** (`fusuma-access`): `tree_update`, `app_update` and `update_of` turn the semantic tree into an AccessKit
  tree (window, roles, names, checked/selected/disabled, slider value and range, field value and hint, bounds, nesting, the focused
  widget, a modal dialog, a polite live toast); `perform` does what a reader asks (click, focus, increment and decrement, type,
  reveal) through `Tree::assist` / `App::assist`, refuses a stale handle (`Gone`) and what is behind a modal. The desktop crate's
  `accessibility` feature (winit adapter: AT-SPI on Linux, UIA on Windows, NSAccessibility on macOS) tells the reader after every
  frame; `--features accessibility` on the showcase. **Not tried with a real screen reader** (Orca, NVDA, VoiceOver): the tests check the
  tree and the requests. Still to do: the web (ARIA), Android and iOS adapters, text selection and caret for a reader, and live
  regions beyond the toast

- [x] **Tones** (`Tone`: info, success, warning, danger; `Colors::{success, warning, info}` in every palette and in the generated
  ones, found by the same contrast search as `danger`; `Surface::Tone` solid with black or white text that reads, `Surface::ToneSoft`
  a tinted card): every tone stands out of every page at 3:1 and its text reads at 4.5:1 in all palettes
- [x] **Components made of views** (`crates/fusuma/src/reactive/components.rs`, no new node kinds, tested in `reactive_components.rs`: what
  each builds, which message each part sends, 0 allocations when nothing changed): `alert`, `banner`, `tag`, `stat_card`,
  `empty_state`, `skeleton`, `snackbar` (with an action), `chip` (a toggle button: any number on), `segmented`, `breadcrumbs`,
  `pagination` (`page_window` for every page of every size, checked against the rules), `steps`, `accordion` (the body is kept and
  hidden, so it keeps its state). The showcase has a **Components** page that uses all but the accordion and answers each (a test presses every part)
- [x] **Gauge** (`Kind::Gauge`, `Tree::gauge`, `gauge()` view): an arc of 270 degrees with a number, stroked from a sine table in
  integers (no float, no allocation); 19 points, because the integer renderer holds about 20 segments of a stroked path
- [x] **Layout:** a wrapping row (`Kind::Flow`, `wrap()`), a grid of equal columns (`grid(cols, ..)`, `Tree::grid`; each row as tall as its
  tallest cell), both without allocation and following the width the parent gives them (two passes, like a paragraph); and
  **right-to-left** (`Tree::set_rtl`: rows, wraps and grids start at the right; the text itself is not reordered or shaped)
- [x] **More components made of views** (all in `components.rs` / `calendar.rs`, tested in `reactive_components.rs`): `spinner` (a real
  turning node, still where there is no motion), `bottom_sheet` (a modal dialog on the bottom edge), `kbd`, `dismissible_alert`,
  `rating`, `page_dots`, `carousel`, `timeline`, `table`, `split_view` and `split_view_vertical` (a `Splitter` node that a drag or the
  arrow keys move, along its parent), `select` (button and menu), `combobox` (suggestions under the field, so it keeps the focus),
  `tree_item`, `image` (RGBA, `include_bytes!` or flash; shades in a text UI), line, area and bar **charts** (`Kind::Chart`, up to 32
  samples), a month **calendar** and a **time picker** with the date arithmetic (`weekday`, `days_in_month`, `shift_month`,
  `step_time`)
- [x] **Text areas** (`text_area`, `TextField::rows(n)`): Enter breaks the line, Up and Down move between lines, a press picks the
  line, Home and End go to the ends of the line; no wrapping, and the text is the field's 64 bytes (250 with `long-text`)
- [x] **System:** text scaling (`Theme::with_text_scale`, the person's font size: text and controls grow, nothing else),
  **drag and drop** (`set_draggable`, `set_drop_target`, `DragStarted`/`Dropped`/`DragCancelled`, a ghost and the target outlined, the
  `draggable` and `drop_target` views)
- [ ] **Still to do:** bidirectional text and shaping of right-to-left scripts (the renderer draws left to right), soft wrapping in a
  text area and a longer text for it, a combobox that filters by itself, dragging with the keyboard, a floating (popover) combobox
  menu that does not take the focus, line charts with more than 32 points or a time axis, a date range picker,
  spinner and gauge animation on the text UI beyond one cell
- [x] A `Widget` trait for custom widgets (`fusuma-ui/src/custom.rs`: `Widget` with `Props`, `State`, `measure`, `paint`, `paint_cells`,
  `pointer`, `key`, `describe`; `Tree::custom`, in a view `widget(..)`; `ShaderBox` is one). It needs no `alloc`: props and state are
  packed into the node
- [ ] Port the Hibari OS launcher to Fusuma widgets
- [x] **Gallery pass, button variants** (`ButtonVariant::{Danger, Tonal}`, `Button::{ghost, danger, tonal}`; `Theme::tinted_button` gives every design both from its colours): the Buttons, Selection, Controls, Data, Progress, Text and List pages are cards with a heading (`boxed`) in a grid that follows the responsive columns, charts size to their card (`Look::card_w`), the empty part of a slider or bar uses the border colour (it was nearly the card colour). Also: `check-layout` is a feature of `fusuma`, the gallery and the showcase, and the allocation tests stand aside under `--all-features`; a blur layer on Vello CPU with worker threads is refused (it panicked) so the group is drawn as it is; vello-common clips and gradients need no `std` maths. **Not done:** the other pages (Components, Navigation, Bars, Pickers, Reading, Effects, Images) keep their old layout.
- [x] **Gallery pass, cards and fixes** (`examples/gallery/src/pages.rs`, `fusuma/src/reactive/more.rs`, `fusuma-ui/src/widgets.rs`): looked at every page on a desktop and a phone, in a browser. Fixed: a progress bar and a gauge track drew in the card colour and were not seen (`border_strong` now); joined buttons (`toggle_group`, `button_group`) shared one width and were cut (`Und...`), now they keep the width of their labels; a row with a spring in a card (Status, Cost, Kyoto) had the spring at no width, now `Fill`; `boxed` cards stretch what is in them (a bar under its label filled nothing). Bars, Components, Patterns, Pickers, Navigation and Typography are cards in a grid (one column on a phone, two on a desktop, three on Controls, Progress and Typography where there is room), with the old single column kept for the watch; Controls got a Disabled card, Progress a Gauge and spinner; Tabs drop their icons on a narrow screen so labels stay whole. Tests: `joined_buttons_keep_the_width_of_their_labels`, `a_row_with_a_spring_puts_its_value_at_the_card_s_far_edge`, `the_bars_of_the_progress_page_fill_their_card`, `a_screen_of_cards_shows_three_across_where_the_room_is` (each mutant killed). The split button, the pagination and pager arrows and the tree fold are icons now (`ChevronDown/Left/Right`), not the letters `v < >`: the web accessibility tree already names an icon-only button by its icon (`fusuma-access`), as the calendar arrows did (test `the_arrows_are_icons_a_screen_reader_can_name_not_letters`; the component tests find them as `@chevron-left`). Every card has a small mark in the brand colour before its title (`heading`; not in the text UI). **Found on the way:** since the web host became a crate it put the palette of its settings over the one in the address (`?palette=`), so every frame drew the default; `Config::on_start` runs the app's start-up choices after the host's (checked in a browser: `cyberdeck-cyan` and `washi` draw again; no native test, the host is wasm only). **Not done:** the Interaction combobox card is as tall as its row (rows of a grid are equal, and it holds the suggestions); the gallery's own Previous and Next buttons are still `<` and `>`.
- [x] **Pins at the middle and the edges** (`tsubo::style::Pin::{Center, Top, Bottom, Left, Right}` beside the four corners; `tsubo::pin::size` takes the pin first): on an axis a pin centres, the offset is the room a `Fill` keeps free on both sides (CSS `inset` with equal sides), on the others it is the distance from that edge. 9 of 9 mutants of the placing code caught; `tests/walk.rs` and the `tree` and `ui` fuzz targets use them. **Not done:** per-side offsets other than the one distance; pins on a grid cell.
- [x] **Ellipsis for a label** (`fusuma-ui/src/ellipsis.rs`, `text-overflow: ellipsis`): a label too long for its box ends in `…` instead of being cut through a letter, in pixels (measured by the renderer) and in cells (`Glyphs.ellipsis`: `…`, or `~` in ASCII, settable in a cell theme file). Binary search over character ends, at most ~10 measurements, no allocation (a stack buffer of `TEXT_CAP + 8` bytes); spaces before the mark are dropped; an icon is never shortened; a font without the mark leaves the text whole for the clip. 13 of 13 mutants caught (two survivors got tests: a mark as long as the buffer, padding in cells); the `ui` fuzz target has an op for narrow labels (157k runs clean). **Also buttons, tabs and list items** (`Tree::fit_icon_text` in `iconed.rs`: the icon and its gap are not for the text; the room is the box less the two `md` paddings): test `a_button_a_tab_and_a_row_narrower_than_their_text_end_in_an_ellipsis_that_fits` (with an icon too; 6 mutants, all caught). **Not done:** (a paragraph line clamp is done: see "Line clamp") the cell renderer for buttons, tabs and rows (they clip there); a mark in the middle of a path-like text.
- [x] **Fuzz target `vector`:** any text given to the SVG reader, the Lottie reader and their small parsers (`svg::color`, `svg::transform`, `svg::parse_path`) is read or refused, and what was read is drawn at any frame into any rectangle (including the ends of `i32` and NaN frames); 6.1M runs, no finding.
- [x] **Horizontal scroll container** (`Tree::scroll_x`, `fusuma::scroll_x`; `Kind::Scroll { x, .. }`): a row that scrolls sideways (CSS `overflow-x: auto`). Layout runs the content along a row with an unbounded main axis and clamps the offset to `content - width` again when the content or the window changes; drag, rubber band, fling, bounce and snap (`Style::snap`: a card's left edge) work along the row; the wheel turns the nearest column and a row only where no column holds it; a drag is handed to the row or to the column round it by its direction (a mostly sideways drag to the row, a mostly vertical one to the column); focus moving to a hidden card reveals it; the scrollbar lies along the bottom (pixels and cells) and fades by redrawing only its row. It is drawn whole when it moves, not as shifted pixels. 15 tests in `scrollx.rs` plus a cells test, a shift test on both renderers and a view test; every mutant of the new branches is caught (six needed a new test, one was equivalent and the code was simplified). Fuzz `ui` builds one. **Not done:** right-to-left (the row is left to right in a right-to-left tree), a horizontal wheel or shift-wheel (`Pointer` has one wheel axis), (sticky children along a row are done and tested), a virtual row of cards (`virtual_list` is vertical), keys that scroll a focused row without moving the focus.
- [x] **Component reference in the source** (`crates/fusuma/src/reactive/*.rs`): all 120 public functions that make a view (and the date and page helpers) have a doc comment with an `# Example` that is run as a doctest (124 of them). An example builds the view in a tree (`fusuma::doc::built(&view)`, hidden from the docs: a tree of 128 nodes laid out in cells) and asserts what it made (its texts, its node count, which node is hidden), or calls the helper and asserts its numbers. `crates/fusuma/tests/docs_examples.rs` fails when a new public function there has none (mutation-checked). Writing the examples found two wrong sentences in the docs (`show` keeps its content in the tree, hidden; a sprite's letters are `# o i s w d b`). Each example also draws its view to PNG, dark and light, when `FUSUMA_DOC_PNG=<dir>` is set (`just component-shots`, into `docs/components`, 106 views). **Not done:** a picture for the views that need a press or a host to show anything (a hover card, a host surface), examples for the builder methods of the views (`.on_press`, `.primary` and so on are only shown in use), a page generated from the source.
- [ ] **Other CSS gaps worth having:** (per-side margins and `align-content` in a grid are done: with any value but the default `Start` the auto rows keep their height and move as in a wrapping row; test `the_rows_of_a_taller_grid_sit_as_align_content_says`, two mutants killed). Left out on purpose: `order` (no style bit left), subgrid, multi-column, floats, margin collapse, `calc()`, vertical writing, container queries (`Screen::responsive` covers the screen case). See `docs/CSS.md`.

## View layer

The Elm architecture on the retained tree (design in Decisions). Gates for every step: zero allocations in a running
session, a node at most 184 bytes (aim 128), a view pass under 1 ms on the S3, a small update still 12 ms on the watch,
the same pixels as the hand-built page, a message log that replays to the same state.

- [x] **The Elm layer** (now in `fusuma` itself, `fusuma::Program`, `fusuma::button`; the toolkit is `fusuma::ui`): `update` is the only place state changes, `view(&State)` describes the screen, and the layer makes
  the tree match it. Views are values made on the stack and thrown away (the tree is the previous state: setters compare
  first, so only what differs asks for layout or drawing). Children are tuples, `Option` (the page's shape) and `show`
  (hidden nodes, state kept); `named` gives a node an app id; messages are `Copy` values in a fixed table next to the node
  that sends them (no closures, no id paths). Views for every widget: text, buttons, checkbox, radio, switch, slider,
  text field (controlled), list rows, tabs, paragraph, scroll, dialog, menu, toast, gestures, card, badge, avatar,
  stepper, divider. Builds `no_std` for RISC-V and Cortex-M0
- [x] **Every showcase page is a view** (`examples/gallery/src/pages.rs`): ten pages, one `PageMsg`, one `Host` (ten pages then, thirteen now); the
  45 screenshots (desktop dark and light, phone, watch, dialogs) are **pixel-identical** to the hand-built pages, the 46
  showcase tests pass, a running showcase makes **0 allocations** on every page. On the S3 watch a pass of a page's view
  takes **129 to 312 us** (22 nodes 135 us, 32 nodes 205 to 278 us, 40 nodes about 190 us; about 6 to 9 us a node, nothing
  changed or one value changed alike), a small update stays 11 ms and a scroll step 36 ms
- [x] **`Program` and `Runner`** (an Elm program is an `App`, so it runs wherever the showcase does): `update -> Task`,
  `view(&State, &Env)`, `subscription`, `presets`. **`Task`** is a closed, fixed-size value (send, after, focus,
  scroll, toast, hide); **`Sub`** is at most four recipes (frames, every) diffed by id after every `update`, so a recipe
  that is no longer wanted stops by itself; timers and recipes give a `deadline`, so the runner sleeps (`Wake`) between
  them. Tested: a timer subscription, a toast task, a delayed message, a frame subscription that stops when the
  state says so, 0 allocations
- [x] **Message log and replay**: the runner keeps the last `L` messages with their times; `Runner::replay` runs them through
  `update` from a state with the tasks dropped (what a task caused arrived as messages of its own) and reaches the
  same state; a runner started from the replayed state shows the same page
- [x] **Keyed lists** (`each`: rows that stay keep their node, text and focus; new ones are made, gone ones removed, moved
  ones moved: a 200-step random test against the list), **`memo`** (a 16-bit version of the data; a skipped subtree keeps
  its messages), **`imperative`** (hand-built subtrees in a view, so pages can move one by one)
- [x] **`virtual_list` view** (`fusuma::virtual_list(count, row_h, pool, |i| label)`, `.selected`, `.on_pick(fn(usize) -> Msg)`):
  a list of any length in a pool of row nodes. The runner asks each list in the view whether it has scrolled to another
  window before a frame and runs the view again if so (the row text comes from `label`, so the state owns the data);
  a tap sends the row's index in the list, not the pool's. 100 000 rows: a 64-node tree, a rebuild of 1 us (a keyed
  `each` of 1 600 rows: 4 801 nodes, 125 us; `examples/rebuild_bench.rs`)
- [x] **Leaf views check their node** (Xilem's view-state idea): `text(..).title()` that becomes `.caption()` changes its role on the same
  node; a text, button, checkbox or progress view given a node of another kind replaces it in the same place (`Cx::replace`).
- [x] **`Ui::from_toml(text, Events)`** (`ui-data` feature): a screen as TOML (`kind = "column"`, `children = [...]`, widgets with an
  `id` and first values); the app gives one function per widget kind to make the message from the id. Unknown kinds or fields,
  a slider past 1000, nesting past 24 or more than 4096 nodes are errors that say what. `Ui::walk_mut` puts the state's values
  into it. Parse once, not in `view`. Any serde format would do; TOML is the one linked.
- [x] **`examples/showcase`**: a small app as a `Program` on desktop (`cargo run -p fusuma-showcase`): a market of 2 000 symbols in
  `virtual_rows` ticking every 100 ms (0 allocations per tick), a form from `Ui`, an About page showing `Env`. The big
  `showcase` stays hand-driven (3 900 lines, 4 hosts); a port of it is not done.
- [x] **The Elm showcase on the web**: `cargo build -p fusuma-showcase-web --target wasm32-unknown-unknown --features elm` runs it on the
  same canvas host (`Runner::invalidate` added for a lost surface). Looked at in a real browser (Brave, `?renderer=cpu`): it found
  that the example's root column and list had to fill the window (the list grew to 88 000 px otherwise), now a test.
  Not verified: the web dark/light hook (headless Brave ignores `--force-prefers-color-scheme`), the desktop window, WebGPU.
- [x] **Renames and overflow report.** The Elm architecture is the default, so it is no longer named for itself: `examples/showcase` is the
  `Program` example (`fusuma-showcase`), the big all-pages app is `examples/gallery` (once `showcase-manual`), the web crate's feature is `program`, and
  `crates/fusuma/src/elm/` is `src/reactive/` (Xilem's name for the layer; tests `reactive_*.rs`). A page that does not fit the tree was
  silently smaller; now `Tree::refused()` counts it, `Lost::nodes` reports it and a debug build asserts (`reactive_overflow.rs`).
- [x] **Free slots and handlers that grow** (`alloc`): the search for a free node slot starts after the last one taken (1 600 rows: first
  build 10 ms to 0.3 ms), and the handler table `K` grows like the node store, so `Lost::handlers` stays 0 with `alloc`.
- [x] **Box model, checked against Taffy** (feature `box-model`, on with `std`; a chip leaves it off and a node stays 184 bytes, 200 with
  it): least and most size, margin, `justify` (start, center, end, space between/around/evenly) and `align_self`, on rows and columns.
  `crates/fusuma-ui/tests/flex_oracle.rs` lays out 1 500 random containers with Taffy's flexbox (dev-dependency only) and ours and
  demands the same places (2 px for the rounding of shares). Also in: `shrink` (children that do not fit give way in proportion to
  their size, down to their least), fills held by least/most (frozen and shared again, found by bisection with no allocation), the
  least wins over the most, and `aspect`. Differences kept on purpose: `Center`/`End` overflow starts at the edge (CSS spills past the
  start), and a fixed length outside its own min/max is weighed by the clamped size. Also in: `basis` (checked against Taffy), `CrossAlign::Baseline`/`SelfAlign::Baseline` along a row (checked against Taffy; the
  ascent is four fifths of a line, the renderer gives no real one), margins on `wrap` and `grid`, `Style::pin` (out of the flow, at a
  corner of the padding box), `grid_tracks` (fixed, auto and fill columns, `span`; no row spans), `padding_sides`, `Length::Percent` (a share of the room inside the parent; a content length where the parent scrolls, as CSS; checked against Taffy, which keeps the fraction while shrinking, so an overflowing percent that shrinks is skipped in the test) and `row_gap` (lines of a wrap, rows of a grid). Auto margins (`margin_auto`, along and across the flow; checked against Taffy) and a second oracle, `grid_oracle.rs` (column tracks, spans, gaps, margins, align; auto columns stretch to fill and spans grow auto columns, as CSS does; a fill is `minmax(0, fr)`). Known differences are listed in the tests. `rows` for a grid (every row fixed, or equal rows sharing the grid's own height). Row spans (`row_span`): a child lies over the rows below its own, later children go round it, and it is as tall as them (the walk keeps 16 per-column slots on the stack, no table of rows; equal grids support up to 255 columns, but a child extending into zero-based column 16 or later spans one row; size and speed evidence is in TSUBO and AUDIT). Where CSS spreads what a spanning child needs over all the rows it covers, ours gives it to the last row; the oracle keeps spanning children below the gap size, where the two agree. Tiling: `Tiles<T>` (a `Copy` binary tree of cuts in `T` places, no allocation: `split`, `close`, `resize`) and `tiling(&tiles, on_resize, pane)` build nested rows and columns with a `Splitter` between every two tiles; a drag sends the split's place and its position, and the tree keeps what is not touched. Auto rows grow by an equal share to fill a grid with a height of its own (`align-content: stretch`, checked against Taffy). `first_row(Track::fixed(px))` gives a grid a header row of its own (checked against Taffy). `justify_self` and `justify_items` place a grid child in its cell (start, middle, end, stretch); a child with a fixed or percent width keeps it in its cell, as in CSS, and a percent is a share of the cell. Auto columns follow CSS growth limits (a spanning child widens the columns nothing asks for first) and fill columns are rounded to the nearest pixel. The grid oracle now compares widths too and differs in about 1 case in 50,000 (was 1 in 20,000 with spans skipped). `min_content` (CSS `min-width: auto`: a child does not shrink below what its content asks for along the flow) and `safe` (`Center` and `End` across the flow start at the edge when the children do not fit, CSS `safe center`), two bits in `Style.flags` that cost no node size; unit tests only, as Taffy has neither. The flex oracle no longer skips a fill with a least size that overflows (it agreed all along since the solver was reworked; 200 000 cases on four seeds, one difference in 200 000 left); still skipped: a fill with basis, bounds and shrink (about 1 in 14 000 differ: CSS weighs by the base size and freezes by the clamped one) and a percent that shrinks (Taffy keeps the fraction). `min_percent` / `max_percent` give a least or most as a percent of the room in the parent (the top bit of the 16-bit bound says so, no node growth; pixel bounds now top out at 32 767), which with `Length::Percent` and pixel bounds is `clamp()` and `min()`/`max()` of a percent and a length; checked against Taffy in the flex oracle (200 000 cases on three seeds, 1 in 200 000 differ) and mutation-checked. Not done: `fit-content()`, `min-content`/`max-content` as lengths, a track for every row in a grid (a header row and the rest is covered), `align-content`, named areas. A node is 216
  bytes with `box-model` (184 without). Not done: `tsubo` exists (geometry moved from `fusuma-render`, plus `Axis`/`Length`/`CrossAlign`/`Justify`/`SelfAlign`); the
  flex solver (`Plan`, `Item`: grow, shrink, bounds, basis, found by bisection) now lives in `tsubo`, over items, with no idea of a widget; the rest of the
  arrangement still sits in `fusuma-ui` (it reads `Kind` and the theme for content size, so it needs a tree trait with an intrinsic-size
  callback before it moves). Not done: the move itself and an open widget set (a trait object per node costs the speed and the allocation-free guarantee; still waiting for an app
  that needs third-party widgets).
- [x] **A tree that grows** (`alloc`, on with `std`): `N` is the room a tree starts with; when it is full the node store (a `Vec` instead of
  the array) doubles, up to 65 535 nodes, what a node id can name. Without `alloc` (a chip) nothing changes: the fixed array, and a
  page that does not fit is counted in `Lost::nodes`. Ids stay dense indexes (no hashing, unlike Xilem's `HashMap` arena), so the
  benches did not move (trading 5.5 us view+rebuild, 29 us layout; 4 801 nodes rebuild 128 us). Not done: the free-slot search is
  linear, so building thousands of nodes at once is slower than it needs to be (1 600 rows: 10 ms); a free list would fix it.
- [x] **Coverage** (`cargo llvm-cov -p fusuma --features ui-data`): 81.7 % of lines, 84.6 % of regions. New tests
  (`reactive_coverage.rs`): every `Ui` kind built, changed and swapped for every other, slices that grow and shrink, the leaf replace
  guards, `Locale`, `Option` parts (which keep their shape; `show` toggles); TOML: every kind, depth and size limits.
- Decided against, with reasons: Xilem-style message paths (the handler table is allocation-free and works); dirty subtrees and
  entities (a tick costs about 6 us with `lazy`; revisit when a profile says otherwise).
- [x] **UI defined at run time** (`alloc` feature, on with `std`): **`Ui<M>`**, a screen as data (text, title, caption, button,
  checkbox, switch, slider, text field, progress, divider, spacer, and column, row and card holding a `Vec<Ui>`) that is a `View`
  like any other; and `Children` for `&[V]` and `Vec<V>` (as many as there are: extra nodes go, new ones are added at the end,
  the first ones keep their node, text and focus). A node whose kind changed is replaced in the same place; a widget that
  answers the user carries a number of its own (`Handler::ToggleOf`, `ValueOf`, `TextOf`), so one function makes the message
  for every field of a form built from a file. `Program::Msg` stays `Copy`, so a text field sends a number made from its text, as
  before. Not done: reading a `Ui` from JSON or TOML (a `serde` feature on `Ui`); a `Box<dyn View>` (the view trait is generic over
  the tree's capacity, so the open set of views is `Ui` plus the `imperative` hook); entities with `notify` on top of it
- [x] **`virtual_rows(count, row_h, pool, |i| view)`**: a virtual list whose rows are views of any kind (text, price, button: any
  widgets). The pool is `pool` empty boxes, each `row_h` high and as wide as the list, and the view of row `i` is built into
  the box that stands for it, so a widget's message is made with its own row's `i` (no list-level pick). 5 000 rows of
  name, price and a button: a tree of a few dozen nodes, a tap on a scrolled row's button sends that row's index, scrolling
  and updating on the integer renderer allocate nothing (`tests/reactive_virtual_rows.rs`). Rows of different heights: `.heights(fn(usize) -> u32)` (`Tree::set_virtual_heights`; the spacers are the sums of the rows above and below, the pool is found by walking from where it was, so a scroll costs a few rows; setting it costs one pass over the list and giving the same function again nothing). 3 plus 2 tests, 12 mutants killed (the start-of-walk one is equivalent). Not done: heights measured from the content (the app gives them), and a `heights` for the list-item `virtual_list`. A
  row that is a `lazy` view is the way to skip a row whose data did not change
- [x] **`lazy(&key, || view)`** (Elm's `lazy`): a subtree made from any `Hash` key, hashed to 32 bits (FNV-1a, `no_std`); while the key is
  the same the closure is not called, the subtree is not visited and its messages are kept (`Env::stamp()` goes in the key when the
  subtree reads the environment). The node's memo grew from 16 to 32 bits; `alive`, `hidden` and `disabled` share one byte so a node
  stays 184 bytes. `memo(u16, view)` stays for a value you control. **Layout follows what changed, not the tree's capacity**: the
  clearing of the layout, place and paint requests, the measuring walk and the placing walk go only where a request was made (a
  request marks every ancestor), and the dialog and paragraph scans run only when there are some. Trading screen (2 x 40 order
  book levels + 200 quotes, 924 nodes, 5 cells change per tick, `examples/trading_bench.rs`): view + rebuild 31-42 us -> 6 us with
  `lazy`; layout 78-160 us (growing with a capacity of 1 024 to 16 384 slots) -> 31 us at any capacity, most of it text shaping
- [x] **`Env`** (`view(&State, &Env)`, `on_screen(&Env)`, `Component::view(state, &Env)`): what a view is made for besides the state: the
  `Screen` (`env.width`, `env.class()`, by deref), the person's text size (`env.text_scale`, 50 to 400) and a `Locale` (a tag and a static
  table; `env.t(key)`). A view stays a pure function of `(state, env)`: no hidden reader. `Runner::set_locale` and `set_text_scale` make
  the view again, so only what differs is touched; the text size is applied to the base theme (so it does not compound with the display
  scale) and reaches the tree. Changing both while running: 0 allocations (`tests/reactive_env.rs`). **Theme switching** is a runner setting, not a view concern: `Runner::set_dark`, `set_palette`, `set_theme` / `clear_theme` rebuild the
  base theme (a chosen theme wins, else the palette's colours for dark or light, else `Theme::DARK` / `LIGHT`) and repaint; the text size
  and display scale are put on top again. `env.dark` is read-only for views that pick a picture. The host hook is `App::appearance` /
  `Input::Appearance`: desktop sends the window's theme and `ThemeChanged`, web sends `prefers-color-scheme` and its changes (0
  allocations, tests in `reactive_env.rs`). The gallery follows the hook too (`App::appearance` sends `UseDark`). Not done: mobile does not send it
- [x] **Nodes on springs** (`animate_to`, `set_offset`, the `animate` view modifier): the node owns the spring, so the
  view runs once for a new target, not once a frame; a new target in flight keeps its momentum; every frame equals a
  full redraw
- [x] **`fusuma-test`**: find a widget by text, app id or role; click (pointer events) or activate (focus and Enter, as an
  assistive tool does) through the semantic tree; type; let time pass; read the state and the messages; PNG screenshots;
  run and record scripts (`click Save`, `type abc`, `wait 500`, `expect Saved`, `shot name`) with the failing line named
- [x] **Style classes** (`set_class`, `class(..)` on a view): a number every theme hook receives (`button_in`, `item_in`,
  `tab_in`, `panel_in`, `surface_in`), so a design system restyles a widget by name
- [x] **Palettes from a seed** (`fusuma-palette`, std): OKLCH, neutrals tinted by the seed's hue, the main action the seed
  at the lightness that stands out, every text colour searched until it is readable (body 7:1, muted 4.5:1, text on the
  main action 4.5:1 at rest, hover and pressed); checked over 72 seeds and the greys; `cargo run -p fusuma-palette
  --example gen -- NAME R G B` prints the Rust of a palette. The shipped palettes are still hand tuned tables
- [x] **Wake**, **hidden nodes**, **app ids**, **baselines** (0 allocations, node budget): see Decisions and the
  skill's pitfalls
- [x] **An `Option` among the children may come and go.** It had to stay `Some` or stay `None` for the life of the host, and nothing
  stopped a flip: the parts after it were then rebuilt against the wrong nodes. Now a part that comes is built in its place and one
  that goes is removed, and every other part keeps its node, text and focus (Xilem's `Option` does the same with a generation in the
  view's state; here the tree is the state, so the node carries the number of its optional part: one byte in `Node`, which stays 224
  and 184 bytes: `hovered` went into the byte of bits to make the room, and the gate now runs the toolkit's tests as a chip builds it,
  where the 184 is checked). Numbers start again under every container. Past 255 optional parts in one container the last number is shared.
  `reactive_option.rs`: all 256 changes between 16 shapes of a page with four optional parts, focus and messages let go, a part whose
  view replaced its node, slices, a part after a keyed list. `show` is still the one that keeps the node and hides it.
- [ ] The ESP loop still sleeps a fixed 8 ms: touch is polled, so `Wake` saves nothing until the panel's interrupt line
  wakes the loop (the GT911 and FT3168 have one)
- [x] **The big showcase is a `Program`** (`examples/gallery`: `Model`, `Msg`, `Model::update`, a `screen` view, run by
  `Runner`; `Showcase` is a thin wrapper the four hosts and the tests keep using). The header, the sidebar, a phone's Previous and
  Next, a watch's tiles, the theme dropdown, the dialog and the status line are views; the state changes in one place; a recorded
  session replays to the same state (`the_messages_of_a_session_played_again_lead_to_the_same_state`). Same pixels as the hand-built
  one: 384 pictures on the integer renderer (four sizes, dark and light, both designs; home, every page before and after a click and a
  scroll, the open menu, the dialog) compared hash for hash with the commit before. Still 0 allocations in a session.
  What it needed from the layer: `Program::theme` (a theme that is part of the state: asked again after every message, a change
  redraws everything), `styled(style, view)` (a size on a widget with no setters), an array as children (`[V; N]`, for
  `core::array::from_fn` where there is no `Vec`), `.background` / `.round` on a scrolling view, and a runner a host can look into:
  `settle`, `layout`, `paint`, `paint_cells`, `tree_mut`, `theme` (`reactive_shell.rs`).
  What it found: the table of names held 64 whatever the tree, so the 65th named widget silently had none (now a name is kept at
  its node's place, 8 bytes a node, so every node can have one and a node's name is found without a search); `named` on a node
  whose view called it something else before kept the old name, so a tile that came to show another page was still found by the
  page that had gone; a menu and a tab bar from a view did not stretch their rows (the view put its own style over the one the
  tree builds them with); `Runner::resized` with the size it has redrew everything.
  What it costs, measured: a pass over the whole screen with nothing changed is 1.0 to 3.2 us on a watch layout and 1.1 to 4.3 us on
  the tablet one (this machine; `lazy` on the sidebar, the dropdown and the tiles halves it and keeps the screen's view at 2.7 KB of
  stack, where it was 22.6 KB; the dropdown's view is 12.5 KB while it is made). The S3 firmware's code is 73 KB bigger (1 267 to
  1 340 KB), the web build 100 KB (7 068 to 7 168 KB). A message is 72 bytes, because it can carry the text that was typed
  (`InputText`, 65), and every place in the table of 256 handlers is as big as a message; a palette in a message (144 bytes) is why
  the host's colours travel as two numbers. Two things kept the code from doubling: the page's box is made by hand, so a page is
  not compiled once for a scrolling box and once for a column, and the wrapper calls `settle` in a function that is not generic,
  then `Runner::paint`, so the views are not compiled again in the host's crate for each renderer (the terminal host's code went
  from 1 511 to 1 006 KB with these two).
  Not caught by a test: the design in the sidebar's key (the spacing, which is in it too, changes with the design) and putting a
  new page's box where the old one was (it is always the last child).
  Not done: the view pass was not
  timed on the S3 after this (the `demo` build logs it); the crate was renamed from `showcase-manual` to `gallery` (it is the big all-pages app the hosts run).
- [ ] Node at 128 bytes: needs the text out of the node (a shared arena with compaction); about 7 KB on a 112-node tree (the showcase has room for 256 nodes now: roughly double, not measured)
- [ ] A flash-per-added-page report, and a `riscv32imc` size report (no C3 board here: Tier 0 is proven by the allocation
  test and the `no_std` builds until there is one)
- [x] **Scoped effects as subscriptions** (they stop when the state stops wanting them, so nothing is ever cancelled by hand): `Sub::once`
  (an auto-dismiss: fires once after its time, silent while it stays wanted, a new start when it comes back, a deadline so the loop
  can sleep), `Sub::keys` (a shortcut: a `Some` is consumed, a `None` goes to the widgets) and `Sub::resizes`. `on_screen` covers the
  changes a layout cares about
- [x] **Work that takes time** (`async` feature of `fusuma`, off by default, needs `std`): `update` returns `Task::perform(id)`,
  `Program::perform(state, id)` makes the future (`Work<Msg>`, a boxed future that ends with a message), and the runner keeps
  it (`JOBS` = 4 at once) and sends the message it ends with. Only the number rides in the task, so a task and a message stay
  `Copy` and the chip build is as it was (nothing of this is compiled with the feature off). No async runtime is linked: the
  runner polls a future in `tick`, and only when its waker asked, so a future from the browser (a `JsFuture`), one over a
  thread (`blocking(f)`, in the crate) or one a runtime of the app's own fills all work. An answer too big for a message goes
  through an `Inbox<T>` the state holds: the future puts it in and ends with a small message, `update` takes it out. The
  answer is a message like any other, so the log has it and a replay needs no work done (what was in an inbox is not in the
  log). Work past the four places is counted in `Lost::jobs` and stops a debug build. Tests in `reactive_async.rs`,
  mutation-checked (13 of 13); the gate lints it, checks it for wasm and tests it in both profiles.
  **Cancelling:** `Task::cancel(id)` drops the work called `id` where it stands (the future is dropped, its message never
  comes); `Task::cancel(id).and(Task::perform(id))` starts it again with what the state says now.
  **A host that can be woken:** `App::waker(waker)` (new, default does nothing) gives the app a way to wake the platform's
  loop; the runner hands it to the work it starts, so an answer wakes the host and the runner asks nothing of the clock. The
  desktop host gives one (winit's proxy; its user event is now an enum, `Wake` or the screen reader's), the web page gives
  one (it asks for a frame). A host that gives none (terminal, boards) is asked back every 16 ms (`JOB_POLL_MS`) while work
  goes on, which costs a look at a flag, not a frame. Work a message of a tick started is looked at in that tick, and work
  that woke itself while it was looked at keeps the next tick coming, so nothing waits for a tick that a sleeping host
  would not run.
  **An example:** the Load page of `fusuma-showcase` (`cargo run -p fusuma-showcase`): in a window it reads its own
  program file on a thread (`blocking`), in a browser it fetches its own page (`JsFuture`), with a spinner, a Cancel button
  and the answer through an `Inbox`. Seen in Chrome (the web build with `--features program`): "Fetched 644 bytes of this page
  from its server", on a page with no other reason for a frame, so the waker is what drew it.
  Tests: `reactive_async.rs` (11, mutation-checked 24 of 24), the example's `tests/app.rs`; the gate lints the feature, checks
  it for wasm and tests it in both profiles.
  **Follow-ups (done):** an inbox can record what `update` took out of it and give it back (`Inbox::recording()`, `takes()`,
  `Inbox::replaying(takes)`; a take that found nothing is kept too, because `update` may take whenever it likes), so a session
  with loads replays exactly: `Runner::replay(state_with_a_replaying_inbox, log)` leads to the state the session ended in, with no
  work done (test `a_session_with_loads_replays_from_its_log_and_its_takes`, mutation-checked 6 of 6). Built for boards: feature
  `async` of `fusuma-platform-esp` and `fusuma-showcase-esp` (`nu scripts/showcase.nu build --board c6-lcd-147 --features async`
  and `s3-amoled-164`, both link); ESP-IDF has `std`, threads and `blocking` are there. The ESP host now gives the app a waker
  (its frame loop parks for at most 8 ms, `POLL_MS`, and a wake from the app ends the park): an answer is shown at once. The
  sleep is still a touch poll, because the panels have no interrupt line used here, so the loop does not sleep longer.
  The desktop wake was seen in a window: the Load page with its spinner taken out (so no frame subscription kept the loop
  running) went from "Loading" to the answer with nobody touching the window.
  Not done: not flashed, so the ESP park/wake is built, not run on a chip; the e-paper loop (`eink.rs`) still sleeps a fixed 20 ms.
  The market's rows of the example overlapped at a display scale of 2 (their height was 44 pixels whatever the scale): the
  row height now follows the screen's scale and the text size (`row_height(env)`; a virtual list's rows can be made higher or lower, `Tree::set_virtual_row_height`, which
  `virtual_rows` and `virtual_list` views call on every build). Test `the_rows_follow_the_screens_scale_and_the_text_size_and_never_overlap` (five
  combinations) and a unit test of the setter; both mutation-checked.
- [ ] The simulator on the web build (the same scripts in the browser)

## Animation

- [x] `fusuma-anim`: `Fx` (Q16.16), easing (incl. CSS Bezier), `Tween` with delay, stagger and retarget, `Keyframes`,
  `Spring` (stiffness and damping, or response and damping ratio), `Decay`, `Animator<N>`, `rubber_band`,
  `snap_page`, six spring tokens and a composable `Clip` with presets; builds for RISC-V, ARM and Xtensa; Hibari uses it
- [x] **Gravity and bounce** (`fusuma_anim::Bounce`: position, speed, gravity, a floor that can move, restitution cut at 0.98, rest rule; fixed 4.167 ms steps, so the frame length hardly matters) and **velocity from touch history** (`fusuma_anim::Touch`: least-squares slope of the last 100 ms, 8 samples, 0 when the finger was still 60 ms). 12 tests; 17 of 19 mutants killed, 2 more (`vel > 0`, the stop margin) make the test run never finish, which is a kill by timeout. Found: a test with one `Bounce` whose inputs are all constants makes rustc hang with LTO (inputs go through `black_box`). **Not done:** a spring chain, and neither is wired to a widget (no gallery page yet).
- [x] **Avatars** (`fusuma-avatars`, `no_std`, no dependencies, also `fusuma::avatars` with the `avatars` feature): the same seed always gives the same avatar. Five styles (`Robot`, `Creature`, `Identicon`, `Glyph`, `Orbit`, or `Any`), `Resolution::{Bit8, Bit16, Bit32}` (more detail with the grid: rim light and edge shading from 12 cells, dithering and pupils from 24; `detail(0..=2)` overrides), `Tone`, `hue_range`, a whole `Palette`, `Mood` (face), `family` (siblings share style, shape and nearly the hue), `asymmetry`, `outline`, `background`. Output: `role`/`rgba` per cell, `write_rgba`, `to_rgba`/`to_svg` (`alloc`), `Avatar::image` (`render`). It knows nothing about what the avatars are for. 17 tests, 12 mutants (all killed). Contact sheet: `cargo run --release -p fusuma-avatars --example sheet --features alloc -- out.ppm`. **Not done:** a gallery page, a widget (`avatar_of(seed, style)`), pixel-art `Image` widget smoothing off by default already so it draws crisp.
- [x] **`fusuma-anim` gaps vs `dodai-core::motion`:** `damp`, `Shake` (stateless, `at(t_ms)`), `wander`/`wander_between`/`drift` (no allocation: `drift` writes into a slice), `Stretch` (two springs; `Spring::set_config` is new), all Q16.16 and tested against `f64` (exp 0.0006, sin 0.003); 11 tests, 29 mutants, equivalent ones removed. **Not done on purpose:** `Glide` (a `Tween` or `Spring` that can be retargeted already is that: `Animator` does it) and dodai's closed-form spring (the fixed step is kept for MCUs).
- [x] **Web accessibility (the page's hidden DOM):** `fusuma_access::web::page_of` turns the semantic tree into HTML with ARIA (`<button>`, `<input>`, `role=checkbox|radio|switch|slider|progressbar|tab|tablist|option|listbox|menu|menuitem|dialog` with `aria-modal`, `aria-checked`/`selected`/`valuenow`/`valuetext`, an icon-only button named by its icon, icons hidden, every name escaped), each element at the widget's own rectangle. `examples/showcase-web` keeps it next to the canvas (invisible, `pointer-events:none`, scaled to the page) and **patches** it, so the focused element stays the same node; a click, a focus, Enter/Space on a role element, the arrow keys on a slider and typing into a field (`beforeinput` → the field's own text and caret) become `Assist` calls; the keyboard focus of the app moves the DOM focus; a toast is announced through a live region that always exists. Checked in a real browser (Chromium, by script over the DevTools protocol): 132 elements on the Forms page, a row click switches the page, typing keeps the node, the caret and the focus, checkbox toggles once on Enter and on Space, a slider steps, a menu gets `menuitem`s and the focus. 10 unit tests, 13 mutants killed. Since: heading levels (by depth), bars and sliders named by the label before them, `inert` on everything behind an open dialog (so Tab stays in it), paste and input-method composition in a field's copy (checked in Chromium by `Input.imeSetComposition` and a paste event). **Not done:** tried with a real screen reader (VoiceOver, NVDA, Orca: needs a person and a machine with one); the cost per frame of building the page on a big screen is not measured; the same bridge for Android/iOS hosts.
- [x] **The palettes are the source (spec → code), step 1:** the 27 palettes' tokens (`design/palettes`) are hand-edited; `nu scripts/design.nu generate` writes `crates/fusuma-ui/src/generated.rs` (the `Palette` constants), which `theme.rs`, `fusuma.rs` and `cyberdeck.rs` use (the 15 hand-written palettes, `with_accent` and the two `Theme::DARK`/`LIGHT` colour blocks are gone). No-diff migration: the design test, which compares the compiled colours with the token files, passed unchanged. `design.nu check` fails on a stale `generated.rs`. **Step 2 (done):** the numbers of both systems (spacing, radii, text sizes, fonts, control sizes, elevation, motion, decor) are in `design/systems/<id>.toml`; `generate` writes `FUSUMA_THEME` and `CYBERDECK_THEME` (a `Theme` without hooks) and `THEME` in `fusuma.rs`/`cyberdeck.rs` is that plus the hooks. Mutation-checked: a changed number fails `generated` (stale Rust) and, once generated, the design test (stale tokens) and the shape tests. **Not done:** the hooks (button, item, tab, panel looks) stay code, written down in the spec and checked by the pixel test; a third design's hooks would be new code; `Theme::DARK`/`LIGHT` shapes (the blue default) are still Rust; the written spec's prose is still in the test.\n- [x] **Layout animations (FLIP):** `Tree::flip_begin(parent)` notes the children's places, the app changes the tree (reorder with `move_before`, a text or size change), `Tree::flip_end(&flip, renderer, theme, bounds, config)` lays out again and slides each child that moved from its old place on a spring. A second flip in mid-flight starts from where the nodes are (no jump). `MAX_SPRINGS` is 8 now, and a flip notes the first 8 children. 4 tests, 6 mutants killed. **Not done:** shared-element animation between parents (needs the old rect across a reparent), nodes added or removed (no enter/exit), more than 8 children, a gallery page, a `reactive` hook (the app calls the pair itself).
- [x] Shared and layout animations: `Tree::flip_begin`/`flip_end` (reorder, insert and resize on springs), `Tree::move_shared` (a node
  travelling into another container), `animate_in`/`animate_out`; described with the other animation items below
- [ ] Vector animation: a state machine over timelines. Playing is done: `fusuma-vector` reads an SVG and a Lottie subset itself
  (no `velato`, no `vello_svg`) and draws them through any `Renderer`
- [x] **Lottie and SVG** (`fusuma-vector`, also `fusuma::vector`): `Svg::parse(text).draw(&mut r, rect, current_color)` and `Lottie::parse(json)` with `frame_at(ms, looped)` and `draw(&mut r, rect, frame)`. SVG: `svg`/`viewBox`, `g`, `path` (all commands, arcs as cubics), `rect` (`rx`/`ry`), `circle`, `ellipse`, `line`, `polyline`, `polygon`, `fill`/`stroke`/`stroke-width`/opacities/`style`/`transform`/`currentColor`. Lottie: shape and null layers with parents, groups, rect/ellipse/path (animated paths too), fill, stroke, transforms, keyframes (linear, hold, cubic-bezier easing), in/out frames. Everything else is skipped, not refused; sizes and depths are bounded (hostile-input test). No dependencies (own JSON reader). It draws through `fill_path`/`stroke_path`, so the integer renderer shows them too (coordinates round to pixels). 31 unit tests + 15 pixel tests against Vello CPU; ~70 mutants killed (the survivors are equivalent: first-key clamps and an unreachable match arm). **Not done:** gradients, text, clips and masks in SVG; precompositions, trim paths, gradients, mattes, repeaters and expressions in Lottie; the `velato`/`vello_svg` route (heavier, Vello-only, and a Rust bump).
- [x] **Vector widgets and a gallery page:** `fusuma::LottieBox` (a `Widget`, kept in a `static`: `LottieBox::new(include_str!("spinner.json"))`, `widget(&BOX, Play::looping())`) plays a Lottie with the box's own clock: once (it holds the last frame and asks for no more frames), looping (wraps at its length, so the clock never grows) or paused (asks for nothing); `fusuma::SvgBox` draws an SVG still, `currentColor` being the theme's text colour. The text is read the first time it is drawn; what cannot be read is an empty box (64 x 64, 24 x 24 for an SVG) and says so with `is_readable()`. `fusuma_vector::Paths` (a fill and a stroke; every `Renderer` is one through `OnRenderer`) lets `Lottie::draw_paths` and `Svg::draw_paths` draw onto a widget's canvas. The gallery has a Vector page (feature `vector`, on by default; a chip leaves it off and has no such page, `Page::COUNT` follows); the allocation test skips it, since a parsed picture needs an allocator. 11 widget tests against Vello CPU, 14 mutants caught, one test of a `Paths` of its own. **Not done:** a state machine over timelines; a sprite-sheet form of the animation for the integer renderer (a Lottie is drawn as paths, which the integer renderer rounds to pixels and a chip may not have room for); a `LottieBox` that seeks (a scrubber) or reports when it ends.
- [x] **Theme selector (gallery):** the mode is System (the app starts here), Light or Dark: System takes what the platform says (`App::appearance` sends `Msg::System`, kept even while a mode is chosen, so System picks it up at once); Light and Dark ignore the platform. A wide screen has two dropdowns, the design (`DESIGN_BUTTON`, Fusuma / Cyberdeck, each starts with its own palette) and the theme (a Mode row and the palettes of the design that is on, each with a dot in its colour); a phone has one with the designs in it, a watch the list that scrolls. Only the open dropdown's palettes are built (a row is three nodes). Tests: `system_follows_the_platform...`, `the_theme_dropdown_has_system_light_dark...`; `just` pictures `dropdown*.png`. **Mode memory done on the web:** the web host keeps the mode in `localStorage` (`fusuma.mode`: `system`/`light`/`dark`, `Mode::key`/`from_key`, `Showcase::set_start_mode`), reads it at start unless the address says `dark=` or the page is a frame, and writes it when it changes (test `a_kept_mode_comes_back_and_a_stale_word_is_ignored`). **Not done:** the desktop and phone hosts (they need a settings file they can write).
- [x] **Charts (`fusuma-charts`, feature `charts`):** line, area (straight or smooth, the fill fades towards the axis), grouped bars (values over the bars when few), stacked bars, a ranking (bars lying down), a histogram (`bins`), sparkline, donut and pie (a legend beside them when wide, the share written in each pie slice, a chosen slice moves out), radar, gauge (ticks, `thresholds(warn, danger)` change its colour), scatter and heat map (numbers in the cells when they fit), as a `ChartBox` widget over a `Source` of `Chart`s (plain data in a `static`; `Fixed` for a list that never changes; `Show { id, rev }` is the prop, 2 words). Axes get round numbers (`axis`, `nice_step`), colours come from the theme (`Ink`: brand colour, the four tones, a quiet one), so every design and light/dark follow. A tap or drag chooses the point, bar, slice or cell and shows a tooltip; Left/Right step, Escape clears (`changed(index)` goes to `on_change`); `select_at` is the same arithmetic as the drawing. Gallery: a Charts page in a new Data section (Charts, Data, Progress, Long list). Strokes are cut into pieces and fills thinned (`stroke`, `fill_under`) because the integer renderer flattens a path into 160 edges and crosses a row 64 times at most: a test draws 300 jagged points of every line kind on it. Tests: 29 unit (axes, bins, geometry, hit tests, curves, arcs), 14 on a tree (every kind draws, also on the integer renderer; tap, drag, keys, gauge value, the area fade); mutation-checked: the bar edge, key wrap-round. The Charts page is the one page that allocates (the allocation test leaves it out, like Vector). **Not done:** an intro animation, a live (streaming) source in the gallery, a cell (text UI) form (`paint_cells` draws nothing), a second y axis, zoom. **Log axis done:** `Chart::log(true)` / `fusuma_charts::log_axis` (`Axis::log`; a tick for every power of ten, `unit` by the logarithm, numbers at or under zero rest on the first tick; line, area, bars, ranking, scatter, sparkline; stacked and the round kinds ignore it). Unit tests in `scale.rs` (five mutants killed), the hostile-numbers test runs every kind with it, the charts fuzz target sets it. The gallery's Charts page has one (traffic growing 12 to 90,000, next to the line chart).
- [x] **Charts and dates take any number:** a chart shows what came from outside (a sensor, a file), so its numbers are not to be trusted. `Axis::ticks` overflowed (a panic in a debug build) when the span had no end (`f32::MAX` and `-f32::MAX` in the data, or `.range(-f32::MAX, f32::MAX)`): found by drawing all 13 kinds with 11 sets of hostile numbers, 95 of 429 cases failed, all at that line. Now `axis` holds its ends within `LIMIT` (1e30), an axis has at most `MAX_TICKS` (256) ticks whatever its public fields hold, a range too small to cut (`nice_step` gave 0, then not a number) is one interval, and two numbers next to each other far from zero, which rounding put on one tick, keep their range as it is. The calendar's public helpers made their sums in 32 bits: `weekday`, `shift_month` and `step_time` now use 64 (a year past the ends of `i32` is held there). Tests: `hostile.rs` (every kind, three sizes, both renderers, tap, drag and keys), `numbers_at_the_ends_of_f32_still_make_an_axis_with_a_few_ticks`, `years_and_steps_at_the_ends_of_i32_give_an_answer`; 11 mutants, all caught. Fuzz target `charts` (any numbers, kind, size, range, bins and thresholds, drawn on the integer renderer, with a tap, a drag and keys): 14 784 runs in 90 s, nothing found. **Decided:** `charts` and `vector` are `std` features: they allocate while drawing (paths in vectors, numbers written to strings), so they are for the desktop, the web and a board with a heap, and the gate "no allocation in a running session" does not cover their two gallery pages (the allocation test leaves them out by name). A chip build without them is unchanged (`cargo check -p fusuma --no-default-features`). **Not done:** charts on fixed buffers (so that a chip without a heap can draw one), the `charts` target on the Vello CPU renderer (it draws on the integer one only).
- [x] **Calendar and time picker, redone:** the calendar has chevron buttons, the month centred, days 38 px high, at most 336 px wide (`Fill` with a bound, so it fills a narrow card and stops growing), `.today(day)` outlines a day until it is chosen; the time picker is two small cards with an arrow up, the number and an arrow down (the buttons have icons and no text, so a screen reader hears the icon's name). The gallery has a Date and time page (the date written out, the calendar and the time side by side); Pickers keeps the select, tree, fold and split. `Tree::set_id` no longer panics when a tree has grown past `N` (such nodes cannot be named). The demo page has a bar with a way back to the site when it is not in a frame.
- [x] **Live components on the website, and a Patterns page:** the web gallery takes `?embed=1` (`Msg::Embed`, `Showcase::set_embed`): only the page, one scrolling column, no header, sidebar or status line, so a page can frame one part of the gallery and the visitor uses the real widgets (`?page=Buttons&embed=1&dark=1&still=1`). The doc pictures (`just component-shots`) are drawn in the Fusuma design in washi colours, not the old blue `Theme::DARK`. A new gallery page, **Patterns** (Structure), shows what the other pages did not: `empty_state`, `skeleton`, `dismissible_alert`, `hover_card`, a sheet (`bottom_sheet`, at the root like the dialog: inside a scrolling page it is cut off), `navigation_rail`, `scroll_x` and `split_view_vertical`. Test `the_patterns_page_dismisses_opens_selects_and_splits` (mutation-checked), `an_embedded_gallery_is_only_the_page_in_one_column`. **Not done:** (checked: all of these but `host_surface` are on the gallery's Interaction and Patterns pages; `host_surface` needs a host to show anything).
- [x] **Website audit, fixed in `fusuma-website` (`dce086b`, `4ec0d24`):** the workbench lists Charts once, opens a component by name (`/components/#button`), keeps the site's design and mode when the page changes, links its breadcrumb to a page it knows, names its headings apart (no id twice on any page: a test walks every page), has a heading and a no-script list; a component page says its first sentence once, shows the picture of its example, has a description of 50 to 160 characters and lists only its own builder methods (the extractor filters `side`, `after_ms` and `on_dismiss` by component); the wall is tiles with one link each (no frame inside a link), a page picture behind each app and at most six apps running; every page has a canonical address, a card and a picture for a chat; old addresses are real redirects (`_redirects`) and what is asked for by digest is kept a year (`_headers`); the sitemap has `/demo/` and a date; the highlighter knows strings, comments and 33 keywords (fuzz target `highlight`, 500k runs); components are shown on the page whose subject they are (pinned in `scripts/sync.nu`, tested); a print style; contrast of text and code is 4.5:1 or more in the four design and mode sets (measured). 43 tests, line coverage 97 %. **Measured and not done:** the WebAssembly is 6.2 MB (2.4 MB gzip): `opt-level = "s"` made it no smaller (6.4 MB), and `wasm-opt` could not be fetched offline; 212 pictures in `img/components` are still synced and used only on component pages (the others are posters); nothing was looked at in a real browser, because none could be started here; the 14 view functions that are not visual (`blocking`, `work`, `memo`, `host_surface`, `imperative`, `stamp`, `variant`, `page_window`, `scale_samples`, `step_state`, `is_leap`, `first_cell`, ...) have component pages without a running page, and a merged Helpers page was left out.
- [x] **The framed gallery fits small and wide screens, and the page around it keeps its wheel, finger and keys:** found by drawing every page at 14 widths (320 to 2560, as a frame with `?embed=1` and as the whole app) and walking each tree for boxes that leave the screen sideways. (1) The web host declared `Screen::new(0, 0)`, so under 480 px the class was `Watch` and `embed && !watch` dropped the embed layout (a phone's frame showed the back button and the theme dropdown): it now declares a phone (touch) or a desktop, never a watch; the width still drives the responsive rules. (2) Fifteen pages overflowed at 350 wide (Bars by 188 px, Elevation 162, Date and time 64 ...; Patterns by 228 at 390 and still 74 at 768): a text field now gives way in a row (`Tree::text_input` has `shrink(1)` with `box-model`), `toolbar` and `pagination` wrap onto a second line, and the Elevation slots, the Components tiles, the Icons grid, the Agent detail header and the Effects frosted card are `Fill` with a most-size or wrap. (3) Agent watch is a card of at most 280 px centred in a wide page. (4) A framed app lets the page have a wheel turn or a finger that it cannot use: `Tree::wheel_moves(p, x, d)` says whether the app would scroll there; the host does not call `prevent_default` otherwise (`html.embed` has `overscroll-behavior: auto`, `touch-action: auto`), takes no focus at start and takes no keys before a press inside. `Pointer::WheelX` turns a row (a trackpad swipe, and shift with the wheel); `Tree::scrolls_along_row`. `/demo/` no longer blocks zoom; it has a description, a heading and a relative icon. Tests: `examples/gallery/tests/frames.rs` (`no_page_leaves_the_screen_sideways_at_any_width`: 30 pages at 14 sizes, mutation-checked 4 of 4; `a_frame_is_one_page_without_the_header_at_every_width`), `scrollx.rs` (`a_sideways_wheel_...` two tests, 7 mutants killed), fuzz `ui` takes `WheelX` and `wheel_moves`. The Patterns page shows `grid_tracks`. **Not done:** cards of unequal height in a grid still leave a hole under the short one (a grid row is as tall as its tallest cell, and `align_self(Stretch)` on the card did not stretch it: that needs masonry or a stretching grid row); the sidebar's last item is cut with no sign that it scrolls; a framed app that has the finger keeps it to the end of the gesture (no hand-over at the end of a scroll); the app still reads one finger only; no pinch.
- [x] **A grid cell's own `align_self` is heard:** `place_wrapped` (tsubo) and the toolkit's `place_flow` gave every cell of a grid or wrapping row the container's `align`, so `align_self(Stretch)` on a short card did nothing (the holes under short cards in a 2-column grid, found by the framed-gallery pass). Now `tsubo::tree::align_of(own, parent)` decides, also for a stretched child over several rows (`stretch_spanning`). Test `a_grid_cell_sits_in_its_row_by_its_own_align_self_and_not_only_the_grids` (mutation-checked); gate clean. Follow-up: `grid_oracle` draws a per-child `align-self` (one-row children; mutation-checked at 3000 cases), `ui` op 4 and fuzz `tree` already set `align_self` on grid cells (40 s each, clean), and the gallery's `boxed`/`boxed_wide` cards and the Foundations/Shape grids stretch, guarded by `cards_in_a_row_of_a_grid_are_as_tall_as_each_other` (`examples/gallery/tests/frames.rs`, mutation-checked). 
- [x] **A scroll container can keep a faint bar at rest:** the bar of a move fades, so a sidebar that scrolls said nothing at rest. `scroll(..).cue(Cue)` / `Tree::set_scroll_cue(id, Cue)` (`Cue::{None, Bar, Fade, Both}`, one byte in `Kind::Scroll`: `Node` stays 224). `Bar` keeps the bar at `CUE_ALPHA` (140: faint, and past the half that a panel without blending still draws whole) once it has faded; a move still shows it whole. Only drawn where `content > view`, so a list that fits shows nothing. `bar_alpha(ms, cue, theme)` is the one rule (paint, fade step, `scrollbar_alpha`). The gallery's sidebar uses it. Tests: `scrollbar.rs` (rule), `scroll.rs` (`a_container_with_a_cue_keeps_a_faint_bar..`, `a_cue_is_drawn_at_rest_without_any_move`), gallery `the_sidebar_keeps_a_faint_scrollbar_at_rest`, all mutation-checked. `Fade` lays a gradient from the container's own surface colour (`theme.surface(background)`, else the page colour) to transparent over each end that is cut off (28 px, at most a third of the view; top only once scrolled, bottom only until the end; left/right for a row), drawn over the content, under the bar; it needs a blending renderer and draws nothing on a panel without one (`Both` then still has the bar). Test `a_fade_marks_the_cut_ends_only_and_follows_the_scroll` (two mutants). The gallery sidebar uses `Both`. **Not done:** the cell renderer's bar is already always there, so it has no fade (by design, nothing to do); a fade over a container with a `Frost`/gradient surface fades to the card colour, not to the picture behind.
- [x] **Snap after the wheel and `scroll_to`; a long press holds a hover card; sticky on a row (checked):** a snapping container (`Style::snap`) now moves a notch of the wheel from rest place to rest place (`snap_step`: the next top past the offset, whatever the notch size; the end of the content after the last; the same for `WheelX` on a row) and `scroll_to` takes the nearest rest place (`snap_target(.., 0)`). A press held on a hover anchor for its delay opens the card and *pins* it (`HoverLink { pressed, pinned }`, `hover_press`/`hover_release`): it stays after the lift and the `Leave` a touch screen sends, until a press lands outside both the anchor and the card; a press that began elsewhere and is dragged onto the anchor, a short tap and a mouse that only moves in do not pin. `sticky` and `sticky_bottom` already hold at the left and right edge of a scrolling row (test `a_sticky_child_of_a_scrolling_row_holds_at_its_left_or_right_edge`; the older "not done" lines above for the row axis, the bottom and scroll snap on a row are out of date). The `ui` fuzz target now also sets a `Cue` and sends press, lift and leave at a random point; it found `snap_target`'s `i32` distance overflowing for an extreme `scroll_to` (regression test, dev profile). Mutation-checked (4 + 4 + 1 mutants killed). **Not done:** `proximity` snapping and snap alignments other than start; unpinning a card by `Escape`.
- [x] **Line clamp and Escape for a pinned card:** `paragraph(..).lines(n)` / `Tree::set_max_lines(id, n)` (`Kind::Paragraph { max_lines }`, a byte in the padding: `Node` stays 224) shows at most `n` lines (0 = all, the default); the box is that tall (`measure_paragraph`) and the last line ends in an ellipsis when there is more text, whether or not its words fit (`ellipsis::marked`; none when the text ends exactly there or the box allows more). Drawn the same on the pixel renderers and the cell renderer (`paint_paragraph`, `cells.rs`); a box taller than its lines (a fixed height) does not show more. Tests in `ellipsis.rs` (5, three mutants killed) and `cells.rs`; `ui` fuzz sets it. Escape (`Key::Cancel`) closes a hover card pinned by a long press before it does anything else (`hover_unpin`; test mutation-checked). **Flow clamp** done: `wrap(..).lines(n)` / `Tree::set_flow_lines` (`Kind::Flow { max_lines }`, `tsubo::Wrap::max_lines` and `Style::max_lines`) shows the first `n` lines of a wrapping row and gives the children after them no room (a zero rect; `Cursor::left_out`); a grid ignores it. Tests in `tsubo` (`wrap.rs`, `tests/walk.rs`, which re-lays a row that was longer) and `layout.rs`, five mutants killed, both fuzz targets set it. **Not done on purpose:** a clamp in `text_view` (it scrolls, so the text is meant to be seen whole; clamp a `paragraph` instead).
- [x] **The `image` widget smooths:** `image(..).smooth(true)` / `Tree::set_image_smooth(id, on)` / `image_smooth(id)` (`Kind::Image { smooth }`, a bool in the padding: `Node` stays 224) draws a scaled picture bilinearly (`Image::smooth`); pixel for pixel stays the default. Test `a_scaled_image_is_smoothed_only_when_asked` (blocks vs a rising ramp, repaint on change, no repaint when the same; two mutants killed) and a doctest.
- [x] **Per-side margins:** `Style::margin_sides(left, top, right, bottom)` (`Style::margin` sets all four); `tsubo::Style::margin`, `wrap::Child::margin` and `flex::Child::{main_margin, cross_margin}` carry four sides, `Style::margins()` / `margins_in(row, flipped)` give them along the line and across it, mirrored in a reversed or right-to-left flow, in flex, wrap, grid and baseline rows. To keep `Node` at 224 bytes the four margins are bytes in the box, and `align_self`, `justify_self`, `justify_items` and `shrink` (now up to 127) share one `places: u16` and the two spans one `spans: u8` (up to 15 each). Test `a_margin_can_differ_on_each_side` (six mutants killed), `a_top_margin_moves_a_baseline_aligned_child_down`; the flex, grid, wrap and flex-in-tsubo Taffy oracles draw four different margins (three seeds of 200 000 cases clean); both fuzz targets set them (100 s each clean). **Not done:** `margin: auto` per side still uses the four auto bits; no margin collapse (left out on purpose).
- [x] **Snap alignments:** `scroll(..).snap_align(SnapAlign::{Start, Center, End})` / `Tree::set_snap_align` (`Kind::Scroll { snap }`, a byte in the padding: `Node` stays 224; CSS `scroll-snap-align`) rests a child by its start, middle or end at the window's (the rest places are cut to the content). Drag, fling, wheel and `scroll_to` all use them (`snap_points`). Test `a_snapping_container_rests_a_child_by_its_middle_or_its_end_when_asked` (three mutants killed); the `ui` fuzz sets it. **Done after:** `proximity` snapping (`Tree::set_snap_proximity`, `scroll(..).snap_loosely(pad)`: a rest place is taken only within a third of the window of where the content would stop; the wheel then moves by its pixels) and `scroll-padding` (`Tree::set_scroll_padding`, bytes in `Kind::Scroll`: `Node` stays 224), tests `a_proximity_container_snaps_only_to_a_rest_place_that_is_near` and `scroll_padding_keeps_room_at_the_window_edge_a_child_rests_against` (four mutants killed), the `ui` fuzz sets both. **Not done:** padding that differs per side.
- [x] **Shared-element animation:** `Tree::reparent(id, parent, before)` moves a node with what it holds into another container (refuses the root, a non-container, a parent inside it, a `before` that is not a child; disabled state is passed down again), and `Tree::move_shared(id, parent, before, config)` also makes it travel from where it was to where it lands on a spring (`flip_begin_nodes` is the building block). It is drawn inside its new parent, so that parent's clip applies while it travels. 5 tests; the cyclic-parent and parent-link mutants hang the tests (killed). **Not done:** a `reactive` view for it; a cross-fade between two different nodes.
- [x] **Spring chain:** `fusuma_anim::Chain<N>`: the head is pulled to the target and every link to where the one before it is now, so they trail in order and settle one after another; `to`, `impulse`, `snap_to`, `set_config`, `is_at_rest`, `step`. 6 tests, 9 mutants killed.
- [x] **Enter and exit animation:** `Tree::animate_in(id, from, config)` shows a node and slides it to its place; `animate_out(id, to, config)` slides it away and hides it on arrival (it keeps what it holds); calling `animate_to` meanwhile keeps it; with no motion it is gone at the next frame. 4 tests, 8 mutants killed. **Not done:** fading with it (needs a per-node opacity), nodes that are *removed* (not hidden), a `reactive` hook.

## Effects and shaders

- [x] **Gradients and shadows** (`fusuma-render::effects`): `Renderer::fill_gradient(rect, radius, Gradient)` (vertical or horizontal, two
  colours with alpha, round corners) and `Renderer::draw_shadow(rect, radius, Shadow { offset, blur, spread, color })`. **Every backend
  has them**, because the trait defaults use rectangles only (a gradient is up to 256 strips with the corners cut by the circle, a
  shadow is up to 12 stacked translucent rounded rectangles, and none where colours with alpha are not blended); Vello overrides the
  gradient with a real one and says so in `Capabilities::effects`. Both are in the shared conformance suite (the ends are the
  colours, it only gets lighter, nothing outside the box, corners cut, clipped, the shadow fades out and is shifted by its offset).
  The toolkit uses the shadow: `Theme::elevation` (8 px; 0 on a watch's showcase and on a reflective glass) and `PanelStyle::shadow` give
  dialogs, menus and toasts a soft lift, and a toast's damage covers it (the page is exactly back after it goes)
- [x] **Stops in a gradient** (`Gradient::stop(permille, color)`, up to `MAX_STOPS` = 3 between the ends): `Gradient::at` does it, so every
  backend that draws strips or columns has it, and Vello gets real stops. Without stops the colours are the same as before (speed
  checksums unchanged, 45 us across for 400 x 400 with or without). Conformance (across and down), unit tests, `draw` fuzz op; mutation-checked
  (7 of 7 after one dead branch was removed and a test added for a stop past the end).
- [x] **Radial gradients** (`Gradient::radial(from, to)`, with stops too; the middle of the box to its corners). Default (any backend):
  `effects::rings`, up to 256 discs under a rounded clip, biggest first (colours with alpha pile up there); the integer renderer draws
  one pass (`gradient_radial`: a table of 256 colours, nine-bit square root, 3.4 ns a pixel: 553 us for 400 x 400 round, against 117 ms
  in discs), the discs only where it cannot blend or the box is over 2^20 wide; Vello has a real radial. Conformance, integer
  tests (square root exhaustive, one pass like discs, fade, clip, symmetry), `draw` fuzz op; mutation-checked (the 2^20 guard is
  not told apart by a test: the result is the same where nothing overflows). Not done: an off-centre middle, an ellipse, a
  conic gradient.
- [x] **Blur of what is behind** (`Renderer::blur_backdrop(rect, radius, blur) -> bool`; false = this backend cannot, nothing changed). The
  integer renderer does it when it has layer room (it reads the area back into the layer store, runs a running-sum box blur along the
  rows and down the columns in place with a ring of 9, draws it back through the clips, so round corners and rounded clips are soft):
  radius up to 8 px a pass, a bigger blur repeats the pass (3 at most is sensible); 104 us for 240 x 120 (115 us round). Vello says false (no
  readback in its scene). Conformance (skipped where false), unit tests (the running blur equals the slow blur on rows and columns,
  no room / no store / shared room / clip and translate, both directions, bigger reaches further, rounded corner kept), `draw` fuzz op;
  mutation-checked. Not done: widgets that use it (a frosted dialog: needs a translucent fill and care at the edge of the damage, where the blur would
  clamp), a Gaussian, a blur on Vello (needs a filter layer).
- [x] **Shaders are part of Fusuma** (`fusuma_render::shader`; no other crate, no `wgpu`, no new Rust version). A shader is a
  `Shader` (`shade(x, y, &ShaderCx) -> Color`, and `shade_row` for one that is cheaper by the row); a closure is one. `ShaderCx` is the
  box's size, the time in ms and four `i32` parameters (`Uniforms`). `Renderer::draw_shader(rect, radius, &shader, uniforms)` has a default
  every backend gets (rows of up to 64 pixels, runs of one colour are one fill, clear pixels are skipped, under `clip_rounded`; at most
  `MAX_AREA` = 2^22 pixels, and nothing for a box whose far edge is past `i32`). The integer renderer does it in one pass (no allocation,
  128 pixels at a time, blended through `blend_colors_in`, smooth round corners, only what the clip shows is asked of the shader even for a box of
  2^21 pixels each way): 8.5 us for 240 x 120 opaque, 22.5 us round with alpha. A one-bit target gets the same bits as the runs.
  In the toolkit: `ShaderBox<S>` (a custom widget; `ShaderProps::new().radius(8).animated().param(0, v)`) keeps a clock in its node
  and asks for frames while `animated`; it works in a view with `widget(&STATIC, props)`. `dodai-shaders` is a library of shaders that
  implement `Shader`: a plug-in, not a dependency. Conformance (place from the box's corner, translation, size/time/params, round corner, clip,
  empty/off-screen box, alpha), 5 + 4 unit tests and 3 on the integer renderer, a `draw` fuzz op (it found an `i32` overflow at the
  end of the numbers), 2 speed cases; 17 mutants killed. **Text form** done: `TextShader::parse("x*255/w, y*255/h, 128")` (`shader_text.rs`: integer expressions, `x y w h t p0..p3`, `abs min max clamp sin`, no allocation, no panic; errors carry the byte; 5 tests, 14 mutants killed, fuzzed in `draw`, 1.6 ms for a 240x120 box). **One-bit panels** done by the ordered dither of the mono frame: a gray-ramp shader becomes a ramp of dots (test, 3 mutants killed). Not done: a GPU path (a shader written in WGSL for the Vello GPU
  backend, a texture from the host's `wgpu` device).
- [x] **Blend layers** (`Renderer::push_layer_blend(rect, alpha, BlendMode)`, `BlendMode` = Normal, Multiply, Screen, Overlay, Darken,
  Lighten; the default method does Normal and returns false for the rest). Vello: the mode on the layer (`peniko_blend`; a group
  re-begun after a picture was read keeps its mode). Integer renderer: the layer keeps the picture under the group, and `pop_layer`
  mixes each pixel the group changed with it, per channel (`BlendMode::mix`), then fades by alpha (a pixel the group left alone is not
  touched, so a translucent group's pixel counts as the group's own: exact for opaque shapes). Conformance (`blend_layers`, all five
  modes, full and half strength), a `draw` fuzz op, a speed case (a multiplied 240x120 group 143 us), 9 mutants killed.
  `Surface::Gradient` is done (see above). **Done since:** masks and a path clip (see "Mask and blur layers" and "Path clip" below);
  both need the open-clip list of the Vello adapters to hold a shape, and the integer renderer has no cover for any shape but a
  rounded rectangle.
- [x] pixshade and `fusuma-pixshade` (CPU, generators): the shaders are a standalone crate under FusumaLabs (`pixshade` 0.1.2 on crates.io, no
  dependency on Fusuma or Dodai); `fusuma-pixshade::PixShader` makes a generator a `fusuma_render::shader::Shader`, its five
  colours taken from a `Colors` set. Tested: it paints what `pixshade::cpu::render` renders (4 generators), refuses a post effect, follows the theme
  (mutation-checked: a swapped palette slot fails). `PixBox` is the widget form: it reads the theme it is drawn in, so a palette or mode change recolours it with no view work; the Effects page has a "Shaders" row of the four generators (checked in the browser, Fusuma design, dark). **Radiance cascades** (Dodai's `radiance`, Osborne and Sannikov, arXiv:2408.14425) now live in pixshade 0.2.0 (`pixshade::radiance`: `Scene`, `Cell`, `solve`; one core runs it inline, so it works in a browser's wasm) and `fusuma_pixshade::LightBox` draws three scenes (a lamp circling blocks, two lamps and a wall, a lamp behind smoke) lit in the theme's colours; solved at up to 96 px a side and sampled up bilinearly. Tested and mutation-checked: a wall shadows (equal-distance points), the theme colours the light, the clock moves it, bilinear not blocks; the single-core path equals the threaded one. Radiance cost (pixshade 0.2.1 `radiance_bench`, one thread, native): 96² is 3.5 ms at spacing 1 and 1.0 ms at spacing 2 (16 % error against 512 rays, vs 6 %), so `LightBox` solves at spacing 2 on one thread. **Live effects are opt-in**: the gallery's Effects page has a "Live effects" switch, off by default, and builds the moving light, shaders and shadows only when on (tested both ways, mutation-checked). Checked in the browser (Fusuma design, dark); wasm and phone cost not measured. Not done: the post effects (they read the whole previous picture, which a one-pixel `Shader`
  has not), the GPU path (`draw_wgsl` passes 4 integers, pixshade binds 5 palette colours and a time: needs a wrapper).
- [x] Radiance cascades held against the paper (arXiv:2408.14425) and Yaazarai's GM shaders, in pixshade (after 0.2.1) and `LightBox`.
  In pixshade: the march crosses matter by the exact path length in each cell (it stepped half pixels); rays that start outside the
  scene are clipped, not dropped, and every coarse cascade has probes beyond the edge (edge pixels were up to 15 % off); a cascade
  stores the mean of each four rays (pre-averaging, a quarter of the memory); `Merge::Bilinear` is the paper's bilinear fix (no
  light through a wall of one pixel, about 40 % less error against brute force, about 4 times the time, off by default);
  `Cascades::ambient` is light from beyond the edge; `Solver` keeps its memory between solves. Tried and dropped: starting each ray
  where its parent ray ends (the GM shaders' fork), which bends the directions towards the middle of each cone and reads 10 % high.
  One thread costs what it did (96 by 96: 3.6 ms), all cores are 2 to 3 times faster. In `LightBox`: the cheap solve is the
  default (`LightQuality::Fast`), `LightBoxWith` takes `Sharp` or `Fine` from the view so better light can sit behind a setting;
  the light is solved at most 30 times a second and only when the frame shows something new (a kept solver, no memory asked per
  frame); colours are mixed as light (decoded, summed, encoded) and an unlit surface is the theme's own colour exactly. Tested and
  mutation-checked on both sides. The solver is its own crate now, `pixshade-radiance` (with `pixshade-math` for the vector type),
  in the pixshade repo: pixshade re-exports it, dodai-shaders dropped its copy for it (branch `shared-radiance`), and anyone can
  `cargo add pixshade-radiance`. Until pixshade 0.3.0 is on crates.io the workspace patches pixshade to its git revision (root
  `Cargo.toml`): release pixshade, set `pixshade = "0.3.0"`, drop the patch. Not done: the gallery has no quality switch yet, cost
  not measured in a browser.
- [x] Fusuma and Dodai on one pixshade. The whole catalogue of `dodai-shaders` (117 generators, 83 post effects, nine families,
  groups, presets), its GPU host with background pipeline warming and its GPU-or-CPU `Renderer` moved into pixshade;
  `dodai-shaders` is now pixshade plus the Dodai side (themes, playback, toolkit views; branch `shared-radiance`). Here:
  `PixBox` reaches every generator (`generator_index`), `ChainBox` plays a generator with up to three post effects (rendered on
  the CPU at 160 pixels a side at most, 30 times a second, each box at its own rate; `LightBox` had the fault that two boxes on
  one screen made each other solve every frame, fixed the same way), the Effects page shows three chains. The web showcase grew
  from 6.4 to 6.7 MB of wasm. Tested and mutation-checked; drawn and looked at through the Vello CPU renderer, not yet in a
  browser. Not done: the GPU path in Fusuma (`draw_wgsl` passes 4 integers, pixshade binds 5 colours and a time), a gallery page
  that browses the catalogue.
- [ ] `fusuma-shaders` (the engine of `dodai-shaders`, rendering to a texture on the host's `wgpu` device) and shader transitions
  between two pages. The contract is done another way and ticked above: `fusuma_render::shader` (`Shader`, `Uniforms`,
  `Renderer::draw_shader`), `TextShader`, `ShaderBox` in the toolkit, `draw_wgsl` on the GPU, backdrop blur (`blur_backdrop`, `Surface::Frost`).
  `dodai-shaders` needs Rust 1.97, Fusuma is at 1.90: a feature or a raised MSRV
- [x] **GPU (WGSL) shader path:** `fusuma_render_vello::draw_wgsl(&mut gpu, id, rect, radius, wgsl, &Uniforms)` runs a WGSL `fn shade(p: vec2<f32>) -> vec4<f32>` (straight colour out; reads `u.size`, `u.time_ms`, `u.params`, the same `Uniforms` as the CPU `Shader`) over a box on the GPU, under the clip, the translation and round corners: the module's vertex stage, uniform binding and premultiplying are added, the result is rendered into the scene's hosted texture `id` and drawn as an image. Pipelines are compiled once per source (16 kept); a source that does not compile draws nothing and returns false (validation error scope, native). 8 tests (uniform layout, module order, per-pixel values and the caller's numbers, clip + translate + round corners, bad source then good, CPU/GPU ramp parity, cache bound, blending) and 8 mutants killed (the clear colour is an equivalent mutant: the triangle covers every pixel). **Not done:** the browser (no error scope, so a bad source is a console error there), several boxes with one id in a frame (the later overwrites), shader text from the same string for both CPU and GPU.
- [x] **Mask and blur layers:** `Renderer::push_mask_layer(rect, &[u8])` (coverage per pixel of `rect`, shown where 255) and `push_blur_layer(rect, sigma)` (a Gaussian over the group as one), both ended by `pop_layer` and returning false where a backend cannot (the integer renderer holds neither; Vello GPU has no masks yet and would panic, so it declines). Vello CPU does both and keeps them across a mid-frame read-back (`Layer` enum in the common crate replaces the old opacity tuple). Conformance `mask_layer` (shown/hidden/soft, size refused, translated, past the edges, under a picture) and `blur_layer`. **Path clip on the integer renderer:** a path that is exactly an axis-aligned rectangle (`fusuma_render::as_rect`) is a clip it holds; other shapes need a mask it does not keep (RAM), so it answers false and the caller clips to the bounding box. `Canvas::clip_path` for custom widgets. **Not done:** blur/mask on the integer renderer, masks on Vello GPU (waiting on vello_gpu).
- [x] **Path clip:** `Renderer::clip_path(&[PathCmd]) -> bool` clips to the inside of a path (even-odd), in the translated space, nested with other clips, ended by `restore`; `false` and no change where a backend cannot (default, and the integer renderer, which holds no mask). Vello CPU and GPU do it (`Scene::push_path_clip`, open clips keep their `Edge` so a read-back mid-clip puts it back). Conformance `path_clip` (inside, outside, restore, translate + rectangle), a Vello CPU test across a read-back; mutants: the replay, the scene push and the return value are killed; the clip-state intersect is an equivalent mutant (it only narrows what is skipped). **Not done:** a mask layer (alpha from a picture), a path clip on the integer renderer, a widget that uses it.

## Boards and platforms

- [ ] **First release for a desktop and a web app (0.3.0):** ready 2026-12-17, waits only for the owner's `just release 0.3.0` (NEXT R1 and R2 done: 21 crates pass the dry-run at 0.3.0, README examples compile, CI green on `0fa4bd5`; the six platform scaffolds stay out). Older notes follow: crates.io holds a partial 0.2.0 (render, anim, the Vello crates; no `tsubo`, `fusuma-ui`, `fusuma`), so 0.2.0 cannot be completed and the next version is 0.3.0 (`just release 0.3.0`; `CRATES_IO_TOKEN` is set). Done: all 23 crates in `PUBLISH` pass `cargo publish --dry-run` together at 0.3.0 (the dev-dependency cycle between `fusuma-render-integer` and the two Vello crates broke it: those dev-dependencies are path-only now, which cargo drops when packaging), and `fusuma-access` and `fusuma-platform-desktop` are published, which a window needs. The web host is now the crate `fusuma-platform-web` (`start(Config, |page| app)`, `Page::param`, `local_get`/`local_set`, `App::scrolls_at` for a framed page); the showcase is a 60-line wrapper over it and was checked in a browser (GPU and CPU, touch-sized click, `?embed`, `?dpr`). Tests: `calc` (3, three mutants killed, one redundant line removed), `scrolls_at` (2, two mutants killed). **Still to do before the release:** a fresh outside app built only from the published crates (desktop and web), the touch mapping on a real phone, a docs.rs build check per crate. Also: a real screen-reader pass for `fusuma-access` (it is published as is), and `cargo semver-checks` from 0.3.0 on.

- [x] **`fusuma-doctor`** (`crates/fusuma-doctor`, a Rust program because a user runs it, not a contributor): like
  `flutter doctor`. One area per target (core, desktop, web, android, ios, linux-phone for Ubuntu Touch / Plasma Mobile /
  postmarketOS / Phosh / Librem, esp, embedded, contributing), each a list of checks in `checks.toml` (command, rustup
  target or toolchain, variable, path, pkg-config), required or optional, limited to a system where it must be. Every
  missing piece names the command that installs it. Without names it shows all areas and only `core` and `desktop` fail the
  run; named areas fail it. `--checks file.toml` adds or replaces areas. The rules sit behind a `Probe`, so tests use a
  made-up machine (20 tests, 13 mutants killed). `min = "1.90.0"` on a program compares `<program> --version` (an old or
  unreadable version counts as missing); `fix = "cmd"` on a check feeds `fusuma-doctor fix` (shows the commands, once each)
  and `fix --yes` (runs them, stops at the first failure); `--json` gives the report for a script or an editor; the CI test
  job runs `fusuma-doctor core --json` on macOS and Windows. Not done: a check of an app's own `fusuma.toml`, the version
  of wasm-bindgen against the one the app's `Cargo.lock` holds.
- [x] Desktop (`winit`): mouse, touch, keys, wheel, IME, clipboard; GPU Vello else CPU; sleeps when idle (312
  wake-ups in 5 s -> 0); Linux run, macOS and Windows built in CI only
- [x] `fusuma-platform-embedded`: `Board`, `Driver`, touch tracking (a held finger survives a few failed reads),
  aligned regions, row copies in the panel's byte order, timing; `no_std`, tested with a fake board; builds for
  RISC-V, Cortex-M0+, Cortex-M4F and bare-metal ARM64
- [x] **Boards are files, drivers are per controller**: `crates/fusuma-platform-esp/boards/<name>/board.toml` with its
  sdkconfig and partition table; every controller, pin and option checked, errors name the key. Drivers: CO5300
  (QSPI AMOLED), EK79007 (DSI), FT3168, GT911, LEDC backlight. Hibari reads the same format
- [x] `just showcase-esp` asks the connected chip which board it is, builds for it and flashes `ota_0` (the factory
  app stays)
- [x] The S3 watch on ESP-IDF: touch, bands of even rows through two DMA buffers (the CO5300 takes only even
  rectangles)
- [x] The P4: built after the move to board files; **not flashed since** (no P4 at hand), so its GT911 on the new I2C
  driver and the LEDC backlight from the board file are untried
- [x] Board files for the S3 AMOLED 1.43 (from vendor source, not run) and 1.64 (pins run in weathertrack-esp, not yet through
  Fusuma's driver); `title` (friendly name) in every board file; `showcase install` picks `ota_0` or, on a board without OTA,
  the factory app only with `--backup`/`--force`. The catalog of what is a file, what needs a driver: `docs/BOARDS.md`
- [x] `fusuma-platform-eink` merged into `fusuma-platform-embedded::eink` (it had no dependency of its own); `ssd1680` is a board
  controller (1.54", 2.13", 2.9"), board `s3-epaper-154`; e-paper hardware notes in `docs/EINK.md`
- [x] `[power.i2c]` in the board file (register writes to a rail chip at boot, bus freed after), board `c6-epaper-154` on the TCA9554;
  `[address, register, value, mask]` for registers that hold several rails; board `s3-epaper-397` uses it for the AXP2101 (ALDO3 is the panel's rail).
- [x] A model of the SSD168x memory as a test bus plus the vendor's init sequences (`tests/eink_sim.rs`); done: `y_decrement` for the 3.97"; open: the vendor's waveform table for the 1.54"
- [x] Plain-SPI LCD driver (ST7789, GC9A01), SH8601 and RM690B0 on the QSPI transport, FT5x06 / CST816 / CST92xx touch, the
  expander writes (`[power.i2c]`, with a mask and a delay) and an ID probe for the 1.43's two chips; boards for the AMOLED 1.8,
  2.41, 1.75C, 2.16 and 1.32, the C6 LCD 1.47, the C6 Touch LCD 1.28 and 1.83 and the S3 Touch LCD 1.28. All built, none run.
- [x] Colour e-paper (`Palette`: the 1.54G, the 13.3E6 with two controllers, the PhotoPainter's 7.3"), a reflective LCD (ST7305), and
  boards for the AMOLED 1.75, the C6 AMOLED 1.32, 1.43, 1.64, 1.8, 2.06 and 2.16, the PhotoPainter, the RLCD-4.2 and the 13.3E6. All built, none run.
- [ ] A CH32V003 "EXIO" driver and CST3530 touch (the C6 Touch LCD 2.8), 1.64 V1/V2 `cs` list
- [ ] The C6 (a board file; `esp-hal` as well as ESP-IDF), a Cortex-M board (RP2040, STM32, nRF), a Linux
  framebuffer or DRM board for kiosks
- [ ] The platform picked by target (one `fusuma::run` on every system). Android and iOS run through the desktop host
  (`examples/showcase-mobile`, see *Mobile*); `fusuma-platform-mobile` holds the values a phone gives
- [x] **Web on Vello** (`examples/showcase-web`, `just showcase-web`, a `web` job in CI): the showcase in one
  `<canvas>`, from WebAssembly (3.6 MB, unoptimised, with Inter, JetBrains Mono and the icons). Checked in a headless
  browser: every page, clicks, the sidebar's wheel, tabs, the menu, a toast, a swipe, typing and composition.
  **Vello on WebGPU** when the browser has it (`GpuScene::present` copies the frame into the canvas's texture, no
  read-back; the whole picture each frame), **Vello on the CPU** as the fallback or with `?renderer=cpu` (a changed
  rectangle at a time into a 2D canvas). A **hidden `<textarea>`** follows the focused field: typing, an input
  method's composition (preedit underlined at the caret), paste, copy and cut; the keys edit by word and undo. It is
  `web-sys` on a canvas, not `winit`'s web backend. Not done: the semantic tree mirrored as hidden DOM for screen
  readers, `.wasm` size work (`wasm-opt`, `strip = false`), clipboard read for Ctrl+V outside paste events
- [x] **The web build has SIMD.** `scripts/web.nu build` turns on `simd128` (`--no-simd` for a browser without it): Vello
  picks its fast paths by it when it is compiled and was running its scalar fallback in every page so far, against the rule
  the renderers are chosen by. Measured in Chrome on an M-series laptop, 3456 x 1826, the whole page drawn again 40 times
  (`?stats` keeps the count and the time on the canvas): Vello on the CPU 6.0 ms without SIMD and 4.5 with (per frame, half
  of them empty: read the ratio). The `.wasm` is 2 % smaller with it. The page could draw with the integer renderer for a
  while (`--integer`, `?renderer=integer`: 5.1 and 3.5 ms, 1.6 MB of glyph atlases for the page's seven text sizes); that is
  removed, because the desktop window shows a chip's picture better (below) and no page falls back to it.
- [x] **The desktop window can show what a chip draws** (`just showcase-integer`; `fusuma-platform-desktop`'s `integer` feature
  and `backend = "integer"`). The integer renderer draws the picture a chip's screen would show, and the window shows each of
  its pixels as a square of whole screen pixels (the screen's scale rounded, so 2 on a laptop with a dense screen): the app
  is told of a screen of the window's size divided by that, one pixel to a point, and pointer places, wheel turns in pixels
  and the input method's place are converted (`Canvas::zoomed`, `to_app`, `to_window`, `magnify`). So the glyph atlases are
  the ones a chip has (15, 20, 24 and 30 for the showcase, 200 KB), whatever the screen, and what is looked at is the chip's
  picture and not a sharper one. Never chosen automatically (a computer has what Vello needs), and not linked without the
  feature. This is the place to look at a screen before flashing a board (the page's `--integer` build is gone). `just showcase-integer --size 480x480` opens it at the size of a board (one pixel of the chip to a point of the screen), and `--round` shows it as a round panel does: black outside the circle (`Options::round`, `Canvas::set_round`).
- [ ] An `HtmlView` widget, optional and `std` only (desktop, phone, web): HTML or markdown content (help pages,
  documents, rich text) rendered by Blitz into a texture that Fusuma draws. Not the way to build Fusuma's own UI, and
  never on a chip (Stylo is large)

### Mobile

- [x] **Scaffolds** (`fusuma-platform-mobile` and its `android`, `ios` and `linux` features): the system-specific values translated and tested on
  the desktop (a random run of 200 lifecycle sequences never draws without a surface or in the background; mutated, 3 of the
  checks fail), `no_std` builds for RISC-V and Cortex-M0
- [x] **Android and iOS through the desktop host** (`fusuma-platform-desktop` builds for both; `examples/showcase-mobile` is the app): winit runs an `android-native-activity` activity (`run_android`, started from `android_main`) and a `UIApplication` on iOS, with the same touch, soft keyboard (IME), appearance and renderer choice as the desktop; Vello GPU through wgpu (GLES on the emulator), softbuffer to present. The phone destroys the window when the app goes to the background: the app is parked (`Handler::parked`) and given the next window, so its state lives through it. `Screen::system_insets` / `with_system_insets` carry what the system covers (a status bar, a gesture bar, a notch); `insets()` is the larger of that and the shape's cut-off on each edge. On Android the content rectangle gives them (`input::system_insets`, 4 tests, 6 of 7 mutants killed, the seventh equivalent and removed); the gallery pads itself by `env.insets()` already. The clipboard is the app's own on a phone (no system clipboard crate there). `nu scripts/android.nu run` builds the library for two ABIs, packs, aligns and signs the APK, installs and starts it (`shot`, `log`); `nu scripts/ios.nu run` builds the simulator `.app`. **Seen working:** Android 14 emulator (arm64, `vello-gpu`): the whole gallery draws, a tap changes the page, the app survives Home and return, the content clears the status and gesture bars. **iOS:** it builds, packs, signs ad hoc, installs and *stays running* on the iOS 27.1 simulator; the picture is **not verified** (this simulator returns black screenshots even for Settings). iOS 26+ refuses an app linked against its SDK unless it uses `UIScene`, which winit 0.30 does not, so the binary is linked as built against SDK 18 (`-platform_version`): a stopgap until winit moves to scenes. **Not done:** safe-area insets on iOS; the keyboard's height as an inset on either OS (Android resizes the window, which works); a real device (Android phone, iPhone, signing); rotation checks; TalkBack and VoiceOver; an emulator in CI; Gradle/Xcode project files; `fusuma-platform-mobile`'s lifecycle `Session` is not what the host uses yet.
- [ ] **Android emulator follow-up:** the existing unpublished showcase uses winit and sumie CPU, not the `fusuma-platform-mobile` scaffold. On an Android 14 arm64 emulator, the gallery drew, touch changed page, the soft keyboard opened and ASCII `adb input text` filtered the menu, a back-edge swipe dismissed the Delete dialog, and Home/return restored an open dialog. The host now maps winit `BrowserBack` to cancel and a cancelled touch to leave without release (regressions; 4 changed-line mutants caught, 2 unviable). Status and gesture-bar insets were reported; the keyboard covered content without an observed inset update. GPU-enabled build chose GLES but fell back to CPU because the window offered RGBA, not the BGRA required by the presenter. Vulkan presentation, composition, other lifecycle and focus paths, cross-app clipboard, real-device behavior, frame time and battery remain unverified.
- [x] **The dark/light hook on mobile:** `android::appearance(uiMode)` (night bits 0x30) and `ios::appearance(userInterfaceStyle)` give the `Input::Appearance` a host sends at start and on `onConfigurationChanged` / `traitCollectionDidChange`; undefined leaves the app's own. 2 tests, 5 mutants killed. The activity and view that call them are still to do.
- [ ] **Linux phones:** run the desktop host on postmarketOS (it should already work on Wayland), then the shell's keyboard
  and output rotation from this crate
- [x] **A phone is a phone, not a watch:** `Display` carries the glass size and `Display::screen()` gives the `Screen` (see
  [Screens](#screens-one-description-on-every-platform)); the hosts' `display(...)` fill it
- [ ] A `mobile` feature on the `fusuma` crate (`fusuma = { features = ["android"] }` giving `fusuma::mobile`): tried, and `test_project.nu` refuses
  it, rightly: a published crate may not depend, even optionally, on an unpublished one. It comes with publishing `fusuma-platform-mobile`
  (the roadmap's condition: a host that runs an app). Until then an app depends on `fusuma-platform-mobile` itself. Lifecycle on the web (a
  page going to the background) through the same `Session`

### Screens: one description on every platform

A `Screen` is the one value that describes the device, and every host fills it in the same way. Hosts and board files report
**facts once**; an app never configures display hardware, it reads the result (`form_factor()`, the theme) and the toolkit
derives the rest.

- [x] **Form factor:** `FormFactor` = `Micro`, `Panel`, `Watch`, `Phone`, `Tablet`, `Desktop`. Decided by what the host
  declares (`form` in a board's `[screen]`), then the glass (`with_size_mm`: short side under 55 mm a watch, under 85 a
  phone), then the width (under `MICRO_BELOW` = 260 logical px a `Micro`). Small boards are declared: a 1.28 inch round board
  and a watch have the same glass. `class()` respects it, so a 360 dp phone with its size known is a phone, not a watch
- [x] **Display kind:** `DisplayKind` (`Emissive`, `Reflective`), depth in bits and refresh time (`with_glass`). A reflective
  glass turns motion off (`Screen::theme`, the showcase follows) and, below 4 bits, takes `Palette::PAPER` (`Screen::palette`)
- [x] **Inputs** (`Inputs`: touch, keys, encoder, pointer), `SizeClass` (compact, medium, expanded, follows the window) and
  `Metrics` (touch target, gap, columns per form factor, scaled): reported and tested, **no layout reads them yet**
- [x] **Board `[screen]`:** `preset = "..."` (`SCREEN_PRESETS`: the S3 watch, round 1.28, OLED 0.96, LCD 1.14, e-paper 1.54,
  2.13, 2.9, 3.97, 4.2, 7.5, the P4 7 inch) and any key to override; the ESP build emits `SCREEN`, and the driver sends
  `Input::Screen`, which reaches an app as `App::screen`. `Board::screen()` has a default
- [x] **Hosts report the glass:** ESP `board.toml`; `fusuma_platform_mobile::android::display` (`DisplayMetrics`),
  `fusuma_platform_mobile::ios::display` (points and scale, the model's size), `fusuma_platform_mobile::linux::display`
  (`wl_output` mm, rotation swaps the sizes)
- [x] **Desktop and web report what they know**: a desktop window declares itself a `Desktop` with pointer and keys (touch is
  added at the first finger), so a window dragged narrow gets a phone's layout, never a watch's tiles; a page reports pointer, keys
  and touch (`navigator.maxTouchPoints`) and its pixel ratio. Neither knows the glass in millimetres (winit and CSS have no such
  value). **`Program::on_screen`** turns a change a layout cares about (form factor, class, size class, orientation, reflective) into a
  message; not every pixel of a resize
- [x] **A layout for tiny panels in the showcase** (`Showcase::micro()`: one tile to a row, no palette switcher, short words, buttons
  stacked, small margins; looked at at 128x296 and 200x200). [ ] Still: one that reads `Inputs` and `Metrics`
- [x] **Responsive design system** (`fusuma-ui/src/responsive.rs`): `Screen::responsive()` gives a `Responsive` from the screen alone: `HeightClass` (by logical height, so a phone sideways is short), `Nav` (`Tiles` / `Stack` / `Sidebar`), margin, gutter, the widest content, the room left (`content`), the columns of at least 300 logical px that fit beside the sidebar, the sidebar width; all in pixels (scale applied). The gallery uses it instead of its own breakpoints: a phone sideways shares the title row with the page buttons and has small margins, a wide window stops at 1440 and sits in the middle (`margin_auto`), the Foundations cards fill the columns (`grid`), `paragraph(..).caption()` wraps hints that `text` cut off. `FUSUMA_SHOWCASE_PNG=dir cargo test -p fusuma-gallery responsive_pictures` writes every page at watch, small phone, phone, phone sideways, tablet, desktop and wide sizes. 5 + 1 tests, mutation-checked. **Not done:** container queries (a layout chosen from a node's own width), the other pages in columns, a visual check of every page on the emulator.
- [x] **Insets mode:** `InsetsMode` (`Respect` default, `EdgeToEdge`, `Custom(Insets)`, `Only(Edges)` per side) on `Screen::insets_mode`, set by the host (`Options::insets`) and applied in `Screen::insets()` / `safe_bounds()`; `Screen::raw_insets()` keeps what the shape cuts off and the system covers, so a full-bleed background can still keep its text clear. The gallery's Foundations page has a "Screen edges" choice (host's / whole screen / top and bottom only); seen on the Android emulator (content goes under the bars). 2 shape tests, 1 screen test, 1 gallery test; all mutants killed. **Not done:** immersive mode (hiding the bars), iOS and web values, keyboard as an inset.

### E-paper (reflective panels)

The app draws as always, on the integer renderer or Vello CPU. `fusuma_platform_embedded::eink` does the
rest: `EinkDriver` tells the app what the glass is, quantises the RGB565 picture to one bit (`pack_mono`: threshold or 4x4
ordered dither, a set bit is white), batches damage with a `Planner` (settle time, minimum interval, one union rectangle in
whole bytes, a full flashing refresh every N partials and after sleep) and sends it through a `Panel` over a small `Bus`
trait. Controllers: `Ssd1680` (Waveshare 1.54, 2.13, 2.9 inch), `Ssd1677` and `Ssd2677` (800x480, the two panels the Sticky
has shipped with, told apart by register 0x70 in `Sticky::detect`).

- [x] Quantising, `Planner`, `EinkDriver`, `Panel`, the three controllers over a recording bus; the showcase on both
  renderers, packed frames looked at as images. **Nothing has run on a panel.**
- [x] **Seeed reTerminal Sticky** (3.97 inch, 800x480, ESP32-S3R8, `s3-sticky`): pins from Seeed's ESPHome model, `[power]` and
  `[buttons]` in the board file, `epaper_spi.c` in `fusuma_esp`, the e-paper run loop in `fusuma-platform-esp`, GT911 touch.
  Builds as firmware next to the watch's. The SSD2677 has no published partial refresh: every refresh is a full one
- [ ] **On a Sticky:** which panel it has, the SSD2677's mirror and scan direction, the touch swap, real refresh times, deep
  sleep and the OK-key wake, battery gauge and RTC, the partition table. **Before flashing, back the board up:** `just showcase-esp-backup`
  reads the whole flash to `~/.fusuma/backups` with a checksum and `just showcase-esp-restore-flash` writes it back (`install --backup` does it first)
- [ ] On a Waveshare SSD1680 module (sequences follow Waveshare's V2/V4 drivers): `board.toml` `controller = "ssd1680"`
- [x] **UC8179** (Waveshare's 7.5 inch `epd7in5_V2`, 800x480, black and white): `Uc8179` follows that driver's own sequences (read from its
  source: init, `init_part`, the old and inverted new data, the partial window, sleep); the busy line is **low** while it works, so
  `Bus::wait_busy_low` and the C side's `active_low` exist; `controller = "uc8179"` in a board file (a built-in preset for the panel is
  `epaper-7in5`; no board file for a Waveshare ESP32 driver board yet, its pins are not known). Tested against a recording bus and as the
  showcase on a 800x480 one-bit canvas; **not run on a panel**
- [x] **Four grays** (`Panel::gray4`/`full_gray4`, `pack_gray4`, `gray_level` nearest or ordered dither, `EinkDriver::new_gray4`): the picture is drawn in
  colour (smooth text and edges), quantised to four levels and sent as two-bit pixels; every refresh is a whole gray one. `Uc8179::with_gray4`
  follows Waveshare's `init_4Gray` and `display_4Gray` (black in both planes, dark in the second, light in the first; only on panels sold after
  October 2023). Needs the colour surface (768 KB for 800x480, so PSRAM). Not wired into the ESP loop yet (it takes a board option), **not run
  on a panel**
- [ ] The 4.2 inch UC8176 (it needs a look-up table of waveforms), four grays on the SSD1677/SSD2677, tri-colour and Spectra 6 panels,
  landscape on a portrait panel
- [x] **A one-bit framebuffer** (`MonoFrame` in `fusuma-render-integer`: the integer renderer draws on it, eight pixels a byte, a set
  bit is white, colours thresholded or ordered-dithered as they are drawn, scroll by whole bytes; `EinkDriver::new_mono`; the ESP
  loop uses it): 48 KB for 800x480 where RGB565 is 768 KB, nothing to pack; a partial refresh is checked to be exactly the change
  of the whole picture. Threshold 170 by default (a lower level loses the thin strokes of smooth text)
- [x] **Fixed (was not e-paper):** a paint nobody can see (a focus ring on a widget past the edge) left its request set, so the
  app asked for a frame for ever and drew none; `paint_frame` now answers it (`a_paint_nobody_can_see_is_answered...`, red without the fix)

## Text UI

A separate platform with the same tree and widgets, each drawn in its cell form (`[x]`, `(•)`, `[███░░]`) in a
terminal, over SSH, on a chip's serial console or on a panel. Better than `ratatui` should be shown with numbers:
retained (focus, scrolling, dialogs built in), one app for pixels and cells, `no_std`, diffed output.

- [x] `fusuma-cells` (`no_std`, no allocator): cells, colour depth with fall-back, `Grid`, a diff into runs, an ANSI
  encoder that sends only changes, a key decoder with Alt, SGR mouse reports and UTF-8, wide characters (two columns,
  a tail cell the encoder skips); builds for RISC-V and Cortex-M0
- [x] **A `Measure` trait** (`fusuma-render`): layout asks only for text sizes, so `CellMeasure` lays out in cells with
  no pixel renderer; `Theme::CELLS` is the cell-sized theme (brackets, markers and a switch's width counted)
- [x] **A `CellSink` paint pass** (`Tree::paint_cells`): every widget in its text form (`[x] Wi-Fi`, `(•) Medium`,
  `[ ON ]`, `███░░░`, `[ OK ]`, `▸ row`, `[ Home ]`, a field with caret and selection, a scrollbar, boxes for dialogs, the
  page dimmed behind one, a toast)
- [x] **A cell theme as data** (`CellTheme`): glyphs and the attributes each state adds, `UNICODE`, `ASCII` and `MONO`
  (no colour, every state by attributes); the `[cells]` table of `fusuma.toml` picks a preset and changes glyphs and
  emphasis by name, checked on load (a box must be 3 wide), with the schema
- [x] **Text snapshot tests**: the gallery (every widget, every state) and the overlays in each cell theme, against
  golden files in `crates/fusuma-ui/tests/golden` (`FUSUMA_UPDATE_GOLDEN=1` rewrites them)
- [x] **`just showcase-tui`**: the showcase in a terminal (mouse, keys, resize; `--dump 80x24 Page` prints a frame as
  text; `--ascii`, `--mono`, `--settings`), the same app as the window and the watch; run through a pty in a check
- [x] **A serial console** (`fusuma-platform-console`): frames to any `fmt::Write`, bytes in as `Input`; the showcase
  runs over it in a test (a click as bytes: the next frame is a fifth of the first)
- [x] **A panel** (`fusuma-cells-panel`): a grid drawn through any renderer (blocks, box drawing and bullets as
  shapes, bold, dim, reverse, underline), only the changed runs, one rectangle for the board to send. Not yet flashed
  to a board
- [ ] Measure `ratatui` with `mousefood` on the watch before claiming anything

## Out of scope

- A webview, HTML or CSS
- The C++ Skia
- A design-tool file format such as Rive's (playing Lottie and SVG is in scope)

## Comparison benches and what the layout, view and renderer review found (2026-12-09)

**Tsubo geometry boundary correction:** `Rect::inset_by` now adds each unsigned left/top inset to the signed origin in wide arithmetic before saturating. For a `u32::MAX`-wide rectangle at `i32::MIN`, an inset of 2³¹ now starts at 0 instead of -1. Standalone regressions and a 10,000-input integer reference pass; eight individually compiled selected mutants were caught. These are targeted local checks, not whole-engine mutation coverage; see [TSUBO-MUTATION-CI](plans/TSUBO-MUTATION-CI.md#selected-geometry-boundary-campaign).

**ENG-03 / R1 profiling (partial):** opt-in GPU frame counters and paired dark/light gallery traces separate CPU submission from host-visible GPU completion. Matched Cyberdeck List controls isolate hatch painting as the CPU lead; dots were not called in those frames. A tested diagonal-slope shortcut was discarded for lack of a measured win; matched-copy GPU traces identify repeated Cyberdeck scroll/chart clip masks; a same-pixel synthetic lifecycle control supports investigating reuse but does not establish a gallery GPU cause. Missing counters, presentation asymmetry and platform limits are in [ENGINE-COMPARISON](plans/ENGINE-COMPARISON.md#s-a--r1--first-frame-boundary-trace-partial).

**Vello GPU oracle:** the existing RGB mean gate now has alpha-sensitive fixtures, per-tile/count guardrails and explicit missing-adapter reporting; set `SUMIE_GPU_REQUIRED=1` on GPU runners. Required Metal results and thresholds are documented in [ENGINE-COMPARISON](plans/ENGINE-COMPARISON.md); other adapters remain uncalibrated.

**ENG-09 premultiplied rounding pin (partial):** independent 1D/2D and translucent-alpha calculations now pin the existing staged RGBA8 rounding, with full/partial, changed-damage, text/bitmap and Metal parity regressions. Staged and single-final rounding can differ; no production arithmetic changed. The broader rounding decision remains open. A [separate icon-overlap investigation](plans/SUMIE.md#d5--w9--translucent-icon-overlap-investigation-partial-not-fixed) derives 128-once versus 192-twice, tests the 512/513 GPU boundary, and characterizes a 4×4 size-513 partial crossing and compound-winding discrepancy; these tests do not fix either discrepancy. See also [rounding](plans/SUMIE.md#d5--w9--premultiplied-transform-rounding-pin-partial).

**ENG-06 root-clip slice (partial):** an exact, bounded snapshot reuses only unchanged root clip coverage, without skipping draws; measured warm gallery upload savings, changing-clip cost, invalidation and platform limits are in [ENGINE-COMPARISON](plans/ENGINE-COMPARISON.md#eng-06--s6--exact-root-clip-coverage-reuse-partial-slice). Retained nodes, damage and backdrop dependencies remain open.

**S-D retained-buffer slice:** identical sprite/quad batches reuse their last GPU instance bytes without skipping draws; a paired synthetic Metal trace sent 12,848 instead of 3,212,000 bytes across 250 repeated frames (CPU enqueue median paired ratio 0.623). The snapshot payload is capped, and this is not retained nodes, damage tracking or partial updates. Dynamic-scene measurements and limitations are in [ENGINE-COMPARISON](plans/ENGINE-COMPARISON.md).

**S-C GPU path-cache slice:** bounded second-chance eviction replaces clear-all within the existing 16 MiB logical budget. In a synchronized Metal trace with the GPU atlas disabled, 1.1×-capacity p99 was 3,205.4 → 1,757.6 µs (paired ratio 0.548), with identical frame checksum; 0.9×/2×, hit/byte tradeoffs and the discarded two-page atlas experiment are in [ENGINE-COMPARISON](plans/ENGINE-COMPARISON.md). Atlas and icon-mask clear-all remain unchanged.

**S-C CPU glyph-cache slice:** replace the mask/hint clear-all cliff with bounded incremental second-chance mask eviction and independently bounded hints. A 1.1× working-set trace went from 1,024.2 to 132.2 µs median and 1,557.8 to 184.85 µs p99 under shared load, with coverage checksums equal. Higher retained memory, 2× and 0.9× traces, hit counts, mutations and GPU-test limitations are in [ENGINE-COMPARISON](plans/ENGINE-COMPARISON.md). GPU atlas/path cache and icon-mask cliffs remain open.

**S-B CPU hot-loop slice:** reusable TextShader row programs fold frame/row-invariant expressions, and radial gradients use exact incremental integer distance thresholds. On shared-load M4 Pro alternating process pairs, reused-shader median 781.0 → 722.8 µs (paired ratio 0.9272), radial 545.65 → 249.9 µs (0.4564); the method, p95s, unchanged checksums, differential tests, mutation timeouts, and MCU limitations are in [ENGINE-COMPARISON](plans/ENGINE-COMPARISON.md). This is not a GPU shader implementation or a frame-tail claim.

**GPU oracle arithmetic:** RGB differences are widened before summing. On the same Metal-captured frames, 70 of 126 page means changed; the worst, Fusuma light Icons, rose from 0.300528 to 0.334556/255. The page comparison remains under its existing bound. Five manual channel/operator mutants were caught; localized max/alpha checks and explicit missing-adapter reporting remain open in `plans/ENGINE-COMPARISON.md`.

**GPU path cache accounting:** the 16 MiB logical budget now counts actual `PathCmd` size, key/value entry storage and initialized coverage, including replacement and hash-collision cases. It is not an RSS cap. Exact-boundary, eviction, many-small-entry and oversized-entry regressions pass; seven changed-line mutants were caught, and the 53 Metal GPU tests preserve CPU picture parity.

**Dense rows beyond 65,535:** the toolkit's dense side table retains `u32` rows and sort keys, rather than collapsing them to `u16::MAX`; `Node` stays 224 bytes. A 4,373-child grid with 15-row spans now has non-overlapping rows and the correct 65,595-row extent. Unexpected insufficient packing scratch appends occupied rows instead of placing a child at the origin. All 15 changed-line mutants were caught, including one isolated rerun; ten 40,000-case walk-oracle runs, layout, quality and design gates pass.

E5 profile-only correction (`3b08919`): the CPU gallery oracle previously timed Vello command submission without forcing its lazy rasterization; its reported 27–30% Cyberdeck Charts/List losses are not valid full-frame comparisons. Both engines now finish each timed frame by reading one pixel. Three corrected sweeps, 126 byte-identical image pairs and sampled top-three hot spots are in [ENGINE-COMPARISON](plans/ENGINE-COMPARISON.md); no rasterizer changed.

E4 / audit D3: the web host is an explicit page-lifetime singleton, rejecting duplicate starts before side effects; failed RAF registration clears its pending state and releases its callback, and old canvas listeners are guarded after GPU fallback. The manager's browser confirmed duplicate rejection, GPU fallback to one CPU canvas and RAF failure recovery (frames 5→6). Native regressions, mutation checks and wasm builds pass. Focus, IME, accessibility, retained-old-canvas events and wasm-only mutants remain unverified by manager waiver; there is no unmount or remount. Details are in [DEPENDENCY-AUDIT](plans/DEPENDENCY-AUDIT.md).

E2 makes the standalone dense-grid walk linear for source-ordered placements and accepts a caller-owned per-grid reading-order index for backfilled grids. On the M4 Pro, the 6,400-child backfill median fell from 35.275 to 1.656 ms with index; the unchanged bounded fallback remains quadratic. Scratch cost, mutation and walk-oracle evidence are in [ENGINE-COMPARISON](plans/ENGINE-COMPARISON.md).

T3 (`8c8328a`) skips the tree walk's repeated lookahead for wide-grid spans reduced to one row; a 200-child regression holds both rectangles and style visits (2,222 rather than 16,811). Wide-grid cases run in the two-walk oracle with both feature sets; all 16 changed-line mutants were caught. Capped-fill bisection remains (19 child-list passes for one capped of three fills); timings and gates are in [plans/AUDIT.md](plans/AUDIT.md).

External findings and the A1–A10 queue are in [plans/AUDIT.md](plans/AUDIT.md). A1/A2 (`ce96c13`) fix row-span occupancy through 16 equal columns and avoid bisection where padded fills' bounds cannot bite: 20 to 1 solver passes. `4e866fe` restores the u8 column count, treating row spans reaching zero-based column 16 or later as one row (unlike Taffy; explicit heights can still overflow). Its `wrap.rs` mutation run had 0 missed, 263 caught, 14 unviable and 19 timeouts; the ≤8-column row-span benchmark measured 51–55 ns/child before and 50–53 after on the same host. Column-9 Taffy and 16/17 edge tests pass; the 561-mutant run has 0 missed, 18 unviable and 26 timeouts. `walks_agree` passed five seeds at 40,000 in both feature sets, and the release workspace and layout gate passed. Lines over eight children still rebuild the full `Child` per pass.

A11 (`b41e11f`, `41c5f8b`) adds mutation-checked incremental movement, dense-grid, measurement, baseline and overlay regressions without changing production behavior. Whole-file runs leave 17 tsubo and 10 toolkit survivors, each classified in [AUDIT](plans/AUDIT.md); 32 and 11 timeouts remain open as A11b. Layout, quality and design gates pass.

A10a (`de7260a`) gives each wrapped row its own grow, shrink, auto-margin and justify calculation shared by both walks; the no-flex path stays fast. Taffy oracles and five 40,000-case walk seeds in both feature sets pass; float-accumulation rounding and content-sized percent children are pinned in TSUBO, with no size tolerance. Same-sitting 600-child fixed-flow time was 24.1 → 24.2 µs; growing flows took 96.1 µs, and non-wrapped UI scratch 45.8 → 44.1 µs (short, noisy timings). Node remains 224 and cursor budgets 432/968 bytes. `just layout-gate` and the quality gate pass; changed-line mutation evidence, the whole-file survivor classifications and remaining timeout debt are in AUDIT. The separate sumie stroke half is A10b below.

A7 (`0b1faec`) keeps normal corner distances in u64, rejects fully covered and empty pixels before taking the root, and replaces per-channel box-blur divisions with an exact reciprocal. GPU roots are corrected in wide integer arithmetic: Metal differed by one on a 1000 px corner. Seeded corner and exhaustive 8-bit blur comparisons preserve the old formulas; the wide custom-pixel case is tested too. On the host, opaque round boxes went from 55.9 to 26.1 µs, a rounded clip from 90.5 to 96.8 µs, and blur from 108.0 to 107.7 µs (noise); checksums match. The GPU suite passed 45 tests after rebasing; release workspace and the quality gate passed before rebase. Mutation details are in AUDIT.

A8 (`d0bb8ad`) lends path room to transformed drawings, reuses isolated-group, shadow and mask buffers, and shares renderer path room with shapes, transformed paths and clips. Custom stored-pixel types keep the temporary-buffer fallback, preserving `Embedded`'s auto traits. In the same-sitting `reuse_bench`, a transformed gradient went from 18.075 to 16.726 µs and 45,152 to 0 allocated bytes, isolated compose from 1.472 to 1.566 µs and 2,304 to 0 bytes, and a squircle from 4.004 to 2.968 µs; checksums match. Immediate icon outlines and glyph/icon-mask cache-miss generators remain separate; details and mutation evidence are in AUDIT. Fifty Metal GPU tests, release workspace, clippy and the quality gate pass after rebase.

A9 (`a029060`) keeps bounded complete GPU path coverage in local space, by path and stroke rather than translation or clip. The current clip crops each moved piece; edge bytes go into the atlas on the first draw. Six translated hits and CPU/Metal pixel equality are tested, including changed clips and atlas eviction. Large, unsafe or incompletely bounded paths fall back to uncached clipped rasterization; no benchmark was run. Fifty Metal GPU tests and 205 GPU-feature unit tests pass after rebase; release workspace, clippy and quality gate passed before rebase. Mutation details are in AUDIT.

A10b (`7d1c57f`) adds `StrokeStyle` and the additive `Renderer::stroke_path_styled`: caps, joins, miter limit and dash arrays with phase. The old solid stroke remains byte-identical; the CPU builds a single outline, including closed-dash seams, on both heap and no-alloc tiers. The GPU mixes the CPU's coverage directly; clips beyond its mask capacity use a CPU sprite fallback that can round differently. Twenty style regressions, 53 Metal GPU tests, chip tests, release workspace, clippy and quality gate pass after rebase. Bounds, zero-length decisions and mutation evidence are in AUDIT.

From a read of `tsubo`, the toolkit walk, the view layer and the renderers. The layout items were worked first; the benches,
the view layer and the renderers are not started. Where it stands (2026-12-09, Taffy 0.15.1, one run on a busy machine): `tsubo`
alone 838 boxes from scratch 33 µs against 82 µs (2.5x); `fusuma-ui` 902 nodes from scratch 36 µs against 96 µs (2.7x; it was
86 µs and 1.1x when this was written); a cell that fits 1.5 against 21 µs; a cell that grows 2.9 against 29 µs; 60 deep 9.5
against 139 µs; 600 wrapped boxes 22.5 against 47 µs (2.1x; it was 50 µs, slower than Taffy); 0 against 1 551 allocations.

**Open, in the order to take it:**

1. ~~The gate is red~~ **done 2026-12-09** (`bc5ad95`, `29630fc`): `just layout-gate` prints only the node line and
   `GATE DONE`; `cargo test --release --workspace --no-fail-fast` is green (127 test binaries); the GPU-against-CPU scroll
   test passed 10 runs of 10. `otp_input` builds without `box-model` (without it the digits are not centred across, as
   `justify` is there only with it). `TooComplex` was the Motion page: the integer renderer holds a stroke in 160 edges, some
   8 for each segment (a quad and a join), so a graph of 40 segments could not be drawn; it has 20 now (24 failed, 21 to 23
   not tried), coarser on every renderer. Better: let the integer renderer cut a long stroke into pieces, then go back to 40.
2. **The comparison benches** (next heading): nothing built. First the crate with `tsubo` against Taffy twice and `bench.json`.
3. **Small things left in layout**: the iced table
   under "Cross-toolkit benchmark" below is from before these passes (88 µs from scratch), run it again; `tree` fuzz target
   after the last toolkit changes (`tsubo` was not touched by them).
   Done: the bench for a row of an icon and a text (`icon_and_text_rows`, ours only, Taffy has no text): 200 rows from
   scratch 28.8 µs, one label's text changes 0.4 µs.
4. **Layout, open items** below: where the two walks still differ, the other soft wrapping rows, the size of a node.
5. **Renderers**, before more effects come in: `draw_wgsl` carries 4 integers and a pixshade shader needs 5 colours and a
   time (one block of uniforms, not a wrapper for each effect); then the list under "Renderers" below.
6. **View layer**: the list below.

### Comparison benches fit to publish

The aim: numbers the website can show, made by a script and never typed by hand. Exact numbers (allocations, instruction counts,
agreement with the other engine, sizes) are shown as facts; wall time is shown with its method and its spread.

- [ ] **A bench crate of its own** (`benches/layout-compare`, its own `[workspace]` as `benches/cross-toolkit`, so the other
  engines stay out of the lockfile): Criterion (warm-up, `black_box`, median and confidence interval), not `#[ignore]` tests that print a mean.
- [ ] **One scene description builds every side**, and a bench asserts the rectangles agree (with the tolerance said) before it
  times anything. No comparison without that assert.
- [ ] **Taffy twice**: `TaffyTree` as most people use it (what is measured today), and its low-level API over a flat tree with
  rounding off and no style clone in the timed loop (Taffy at its best). Both are published.
- [ ] **Other layout engines**, each only for the scenes it can express, each with what it is said beside it:
  - flexbox and grid, as Taffy: Yoga (`yoga`, C++ behind bindings), `stretch2` (Taffy's ancestor, as a baseline of where it came from), `ui_layout`;
  - other models: Morphorm (Vizia's), Clay (`clay-layout`, C, one pass, an arena), `kasuari` (Cassowary constraints, what ratatui lays out with);
  - on a microcontroller, where `tsubo` is meant to live: `embedded-layout` (on embedded-graphics, `no_std`), LVGL's flex and grid (`lvgl`, C);
  - layout that cannot be taken out of its toolkit (iced, Slint, GPUI, Xilem and Masonry, egui) goes to the toolkit table below, not here.
  Before a crate is added: that it builds on the pinned toolchain, is still maintained (said when not), and passes `cargo deny` for the bench crate.
- [ ] **Toolkits, as a second table** (layout plus widget work, so never mixed with the engine table). Said for each: what a
  frame does there that it does not do here, and the other way round.
  - iced (there: `benches/cross-toolkit`, its `Null` renderer);
  - Slint (its own layout, compiled from `.slint`; also the one that runs on a microcontroller, so the closest to compare on a chip);
  - GPUI (lays out with Taffy, so its row shows what a toolkit adds on top of the engine row; it builds its element tree again each frame);
  - Xilem (its widgets are Masonry: the view pass and Masonry's layout pass are timed apart and together, since Xilem is the closest in shape to our view layer);
  - egui (immediate mode: a frame is the layout), as a second kind of baseline.
  To find out first for each: whether layout can be run without a window and a GPU (a test or headless harness), and which version is pinned.
- [ ] **The scenes**: from scratch, a small change, a change that moves siblings, a deep tree, a wrapping row, a grid, a new
  screen size; at 100, 1 000 and 10 000 nodes. The ones we lose are in it (600 wrapped boxes).
- [ ] **Exact numbers**: allocations in a pass; instruction counts with `iai-callgrind` on the Linux runner (the same every
  run, so they gate regressions; wall time only informs); stack used; node size; code size of the engine alone (thumbv6m).
- [ ] **What each engine does not do**, as a table beside the numbers (ours: no height from a given width in `tsubo::tree`, 8
  grid columns, no `minmax`, no line placement, no wrapping column, no `order`; theirs: no incremental marks of this kind, allocation).
- [ ] **Where it came from**, in the output: commit, version of each engine, rustc, CPU, date. One Nushell script writes
  `bench.json`; the website draws its table from that file. A CI job on a quiet runner makes it again.
- [ ] **The table below is made from that file** (2026-12-09 it was brought up to date by hand, from one run), and the `tsubo` and `fusuma-ui`
  rows are kept apart: they are different trees (838 and 902 nodes).

### Layout: what to make better

Open:

- [ ] **Where the two walks still differ** (left out of `walks_agree.rs`, each marked `KNOWN` in it):
  - a wrapping row as wide as what is in it, under a box that is, when it is pinned or that box is not its row (CSS
    does not shrink that box, the toolkit wraps), also under a `min` or `basis` larger than the width;
  - a wrapping row in another wrapping row or grid, without a width of its own (the toolkit measures it at its first
    guess);
  - a percent of a box that is as big as what is in it (in CSS not defined either);
  - the root: the toolkit gives it the screen, `tsubo::tree` its own lengths (the test gives it both).
  Not in the test at all: text, baselines, `reverse` on wrapping rows, tracks of grids, `max_lines`, scrolling.
- [ ] **Oracle gaps**: baselines, pins and `max_lines` have no Taffy oracle; overflowing cases are left out; the tolerance is up to 2 px.
- [ ] **Other soft wrapping rows** (beside a box as wide as its content or another that fills, in a grid cell, under a box as wide as its content, pinned) are
  still measured again by every layout that measures anything (`Dirty::SOFT`), and the settling is held to two rounds.
- [ ] **A node is 224 bytes, the aim is 128** (`a_node_does_not_grow`). A quarter of the samples of a layout from scratch sat
  on the first read of a child in `Run::place`: what the walk reads is spread over four cache lines. Split what the walk
  reads from the rest. A large change across `tree.rs`; not started.
- [ ] **A paragraph or flow in the toolkit is still measured twice** beside a box as wide as its content, or beside another
  that fills, where it gets less than the first guess (`room_above`). The toolkit does not use `content_at` yet.
- [ ] **Why a cell that fits and a cell that grows got faster with the better first guess** (2.3 to 1.3 µs, 3.9 to 2.7 µs) was
  measured, same run, with and without, and not traced to a line.
- [ ] **A dense grid still grows with its length** (85 ns a child at 100 children, 3.9 µs at 6 400; a plain one 37 to 68 ns at
  any length), and a long line builds each `Child` again in every step of `Plan::solve`.

Done (each measured before and after; what was tried and not kept is said):

- [x] **The toolkit walk: from 95 to 40 ns a node** (`tsubo::tree`: 36 to 40; different trees, so rough), and a wrapping
  row no longer loses to Taffy. What is left of it is among the open items above (the size of a node, a flow measured twice, the cell cases).
  Profiled (`sample`, 902 nodes from scratch): placing is some 70% of it, measuring 16%. Done first: **a line keeps what its
  children ask while it is placed** (`KEPT` in `layout.rs`, lines up to 8, as in `tsubo::tree`): from scratch 86 to 71 µs
  (Taffy 100 µs, 1.1x to 1.4x), 79 ns a node.
  Then: **the second measuring of a paragraph or flow is of it and what is above it, not of the page** (it was every node
  measured and placed twice whenever the screen changed width; now `settle_paragraphs` marks the ones whose width changed,
  and only what they moved is placed). From scratch 71 to 38.5 µs (Taffy 100 µs, 2.6x), 43 ns a node; 600 wrapped 50 to
  42 µs (Taffy 48 µs, 0.9x to 1.1x).
  Then: **a better first guess, and nothing measured again when it was right**. The guess is the screen (or the nearest
  fixed width above) less the padding and margins on the way down (`room_above`), which is what a paragraph or flow in a
  page of padded columns does get; `settle_paragraphs` then skips the ones measured at the width they got (that includes
  every paragraph with a width of its own, which was shaped twice before). 600 wrapped 42.5 to 23.5 µs (Taffy 47 µs, 2.0x);
  from scratch 38.3 to 35.7 µs (2.7x); cell fits 2.3 to 1.3 µs (16x); cell grows 3.9 to 2.7 µs (10.7x).
  Beside boxes with widths of their own it is measured once now: `room_above` takes their widths, margins and the gaps
  of the row off the guess (`taken_beside`). Shown by counts in the tests (a flow beside a box: every node placed once,
  50 of 50; a paragraph beside a box: shaped as often as one with that width of its own); the benches have no such row,
  and read the same as before (from scratch 36.5 µs, 600 wrapped 24.5 µs).
- [x] **A climb that stops**: `tsubo::tree::measure_walk` no longer measures a node that is only above a change and that no
  child asked to place again (a child that changed or came out another size asks). A text that changed in its card: 3.0 to 1.9 µs.
- [x] **What a line's children ask is kept** for a line of up to 8 (`KEPT` in `tree.rs`), read once in place of three
  times; a longer line reads them again. 838 boxes from scratch: 30.5 to 23 µs (Taffy 85 µs, 3.7x). `Nodes::style` giving a
  reference in place of a `Style` by value was tried and measured, both builds run in turn: 838 boxes from scratch 23.4 to
  25.7 µs (slower), 1 601 boxes 62.6 to 62.0 µs, a change 2.0 µs both. Not done: it breaks every `Nodes` and gains nothing,
  the copies the walk needs while it changes the tree stay.
- [x] **A dense grid finds its children 16 at a time** (`Batch` in `tree.rs`) in place of one look at all of them for each:
  400 children 2 327 to 236 ns a child, 6 400 children 62 to 4.2 µs a child (`speed_of_a_long_grid` in `walk.rs`). It still
  grows with the grid for backfilled placement without the optional caller-owned index (source-ordered dense grids now walk directly).
  Held to a plain search for the first free place (`a_long_dense_grid_...`). The stretched child over several rows was
  measured and is not a cost: 46 to 51 ns a child from 100 to 6 400 children.
- [x] **A wrapping row or text whose width the styles above give is measured once** (`width_given` in `tree.rs`, `Dirty::FLOWS`):
  stretched, filling or a percent down columns from a fixed width or from the bounds, up to 8 boxes. It is measured at that
  width before anything is placed, and again only when a style above it or the width of the bounds changes. Before, every
  such row and text was measured as one line, placed, measured again and placed again by every layout that measured
  anything: on a page of 400 cards with a wrapping text each (1 601 boxes), a label that changed cost 145 µs, as much as a
  layout from scratch (150 µs); now 1.8 µs, and from scratch 63 µs (`speed_of_a_change_among_texts_that_wrap`). Trees
  without such texts measure the same (838 boxes 24 µs before and after). Held to a layout from scratch, to Taffy, and to
  the width each text is then placed at (five seeds of 60 000 trees; 6 of 7 mutants killed, the seventh changes nothing a
  test can see); `tree` fuzz target 92 000 runs.
  Second pass: `width_given` is public and held to the placed width of every box it answers for (random trees now also
  have ratios, auto margins, least and most sizes, and boxes moved to another parent; five seeds of 60 000, `tree` fuzz
  106 000 runs). That found one fault, fixed: a text moved under another parent kept its mark, so the boxes it came under
  did not get one, and a later change of their width passed it by
  (`regression_a_text_moved_under_another_box_is_measured_again_when_that_box_changes_width`). The way down no longer
  climbs again for each box. Tried and not done: asking where the width comes from before asking the content of every
  leaf is simpler, and 7 to 13 % slower from scratch on trees of plain leaves (57 → 61.5 µs, 62 → 70.5 µs).
  Then rows: the only box that fills a row of one line, beside up to 8 boxes that have widths of their own and leave it
  room, has a width the styles give too (an icon and a text), and so has a box with a width of its own that gives nothing
  up. A change of one child of such a row measures what wraps under the others again (`shares_again`). Not said, so
  measured once placed as before: a fill that starts from more than the room (`basis`) or may not be that narrow, a
  second fill, a neighbour as wide as its content. Same checks (five seeds of 60 000, 6 mutants of 6 killed after two
  guards that changed nothing were taken out, `tree` fuzz 104 000 runs). Speed of the other cases: no change seen, on
  a machine too busy that day to tell under 5 %.
- [x] **`Nodes::content_at(id, width)`**: a leaf's height from the width it is given (a text that wraps), measured at its
  widest and again once placed, as a wrapping row. Held to Taffy with a measure function (`walk.rs`, 0 of 303 000 on four
  seeds differ), to a layout from scratch, and in the `tree` fuzz target. The toolkit does not use it yet (`wrap_w`, settle passes).
- [x] **The two walks agree, as a test** (`walks_agree.rs` in `fusuma-ui`): random trees of up to 40 boxes (rows, columns,
  wrapping rows, grids, dense with `alloc`; percents, pins, margins and auto margins, least and most, shrink, basis, ratios,
  spans) are built once and laid out by the toolkit's walk and by `tsubo::tree`; every box must be at the same place, to
  the pixel. A tree that differs is made as small as it can be and counted by kind. 3 seeds of 30 000 and 3 of 40 000
  agree; 10 of 11 mutants killed (the one left makes the first guess of a wrap width wrong, which costs time and not the
  result). It found four faults, all fixed, each with a test of its own:
  - toolkit: the inside of a box with no height had no width either (`Style::inner`), so what was in it came out 0 wide,
    and what was in a box that is all padding sat at its corner;
  - toolkit: a percent that comes out under the padding was counted that narrow and placed as wide as the padding, so it
    stood past the end of its row;
  - toolkit: a ratio made the other side from a length under the padding as written, not from the padding;
  - `tsubo::tree`: a side made by a ratio was measured under its padding and placed at it.
- [x] **A grid without a width of its own is as wide as its columns ask** (found by that test). A grid of 2 columns with
  one cell 124 wide came out 31 wide in the toolkit and 124 in `tsubo::tree`; it is 248 in both now, as in CSS.
  `Wrap::size` counted the widest row of children and not the columns nothing is in, so a grid placed at the width it
  asked for had narrower columns than it was measured with; and the toolkit measured such a grid again at the width it
  was last placed at, so it shrank at every pass. Grids are in the test now, as wide as their content, filling, in
  percent and one in another. 5 seeds of 40 000 agree, 3 of 3 mutants killed. Speed of the benches: no change seen.
- [x] **A wrapping row with no width inside is as tall as the lines it places** (found by that test). The toolkit kept
  0 in `wrap_w` for "not placed yet", so a wrapping row or a paragraph squeezed to its padding was taken for one not
  placed and kept the height of its first guess. "Not placed" is `NOT_PLACED` (`u32::MAX`) now, and 0 a width like any
  other. With it two special cases for a flow as wide as its content had nothing left to do and are gone. 5 seeds of
  40 000 agree, 2 of 2 mutants on what is left killed; benches: no change seen.
- [x] **A wrapping row in a row wraps at the room it has** (2026-12-09). Directly in a row that is too narrow, a
  wrapping row as wide as its content is a question of `shrink`: with 1 it wraps at the room, down to its widest child;
  with 0 it stands as wide as its children ask, past the end of its parent. CSS says so, and `tsubo::tree` does so. The
  toolkit's `shrink` is 0 unless asked (CSS: 1), so for one commit (`8445ad4`) such a row stood past its parent by
  default; an earlier note here called 1 "the default", which was CSS's, not ours. Now `Tree::flow` gives a wrapping row
  in a row `shrink` 1 (with `box-model`; without it nothing shrinks and it wraps at the room as before), as CSS, Compose
  and SwiftUI do, and `Intrinsic::MaxContent` is how to let it stand past. Not in a column: there `shrink` takes from
  the height and cuts lines, which a desktop test showed
  (`regression_a_wrapping_row_in_a_column_that_is_too_short_keeps_its_height`). No screen in the repository had this
  shape (checked with a probe that panics on it: only the tests hit it). Tests:
  `regression_a_wrapping_row_wraps_at_the_room_it_has_unless_asked_to_be_as_wide_as_it_can`,
  `a_wrapping_row_is_wrapped_at_the_room_it_has_by_both_walks`. 5 seeds of 40 000 agree with `box-model` and with
  `alloc`; 5 of 5 mutants killed; fuzz `ui` 85 305 runs; benches: no change seen (from scratch 36.6 µs, 600 wrapped
  23.1 µs). A clamp to `max` in `wrap_at` from that commit is gone: a mutant showed it did nothing once the row gives
  way, and it was wrong when `min` is above `max`.

### View layer: what to make better

- [ ] `view()` runs in whole after every message; only `lazy`/`memo` skip work, and their key is written by hand (a stale key
  shows a stale page). A check in debug builds that a skipped part would have built the same nodes.
- [ ] The fixed limits (`TASK_CAP` 4, `SUB_CAP` 4, a queue of 16, 8 timers) are counted in `Lost` when passed: easy to miss in a release build.
- [ ] A change of `Either` branch drops focus, hover and scroll of what was under it.
- [ ] No hook for when a view goes away (an effect tied to a view cannot be stopped by it).

### Renderers: what to make better

- [x] ~~Vello on the GPU draws the whole scene each frame~~: Vello is gone; sumie's GPU engine keeps its target and draws only the damage.
- [x] ~~An image is copied for each draw~~: on the GPU a picture with an id is kept between frames (`Gpu::keep_picture`, `85ad93e`), and an app's own texture is read with no copy (`Gpu::set_texture`, `c42f6cf`).
- [ ] The scene is recorded again each frame; nothing is kept for a node or a layer that did not change.
- [ ] The text cache holds 48 entries in a `Vec` (a linear search, `remove(0)` to forget); labels are measured and shortened at every paint.
- [ ] Beyond 8 nested scroll or fade levels a node loses its clip or its layer without a word (`OPEN` in `paint.rs`).
- [x] ~~The integer renderer: no path clip and no mask~~: sumie has path clips, mask, blur and blend layers on the CPU and the GPU.
- [ ] No scale and no rotation in `Renderer`; a screen's density goes through the theme, so nothing sits between two pixels.
- [x] ~~The CPU and GPU Vello adapters each write the same code twice~~: both adapters are gone.

## Layout against Taffy (`crates/fusuma-ui/tests/taffy_bench.rs`, run by hand with `--ignored`)

Same dashboard (36 cards in a 4-column grid, each a header row and five rows of three filling cells, 902 nodes), after checking that
both put the last card in the same place. Release build, one Apple M-series core:

| | ours | Taffy 0.15 | |
|---|---|---|---|
| from scratch (the screen gets another width) | 36 µs | 96 µs | 2.7x |
| a cell changes height inside its row | 1.5 µs | 21 µs | 14x |
| a cell grows, so the cards below move | 2.9 µs | 29 µs | 10x |
| allocations in one from-scratch pass | 0 | 1,551 | |
| 600 boxes of different widths in a wrapping flow, the width changes | 22.5 µs | 47 µs | 2.1x |
| a tree 60 levels deep, the leaf at the bottom changes width | 9.5 µs | 139 µs | 15x |

(The figures are of one run on 2026-12-09, after the passes in "Layout: what to make better" above; the machine is noisy, so read the ratio, and repeat runs. What follows was written before those passes: wrapping is ahead now, and the times named in it are the older ones.) Wrapping is the shape where we are not ahead: a wrapped flow walks its lines twice (measure, place) and every child moves, so damage is recorded for each (Taffy has no damage to record). A first version of this table (from scratch 32 µs, 2.9x) was wrong: it changed the style of the root, whose width the screen sets, so
it measured a place again and not a layout at another width. A box that grows used to place the whole page again (25 µs); the
cards that came out as big as they were are now moved as they are (`Tree::put_child`), which is the 3.8 µs. Open: a layout from
scratch measures every node and places every node; most of its 53 µs is the walk over the nodes (about a fifth is measuring, the rest placing), not the arithmetic; a sampling profile (`xctrace` Time Profiler on a release build with symbols) is the way to find the next cost.

The `ui` fuzz target now builds the box model (percent, least and most sizes, margins, spans, pins, tracks, `justify_self`) and turns on
`fusuma-ui`'s `check-layout` feature, which lays the whole tree out on a copy after every layout of only what changed and panics when
the two differ. In about an hour of fuzzing it found, and each has a test: a baseline that overflowed on boxes of billions of pixels, a
shrink share that overflowed, moving a box that sits at the edge of what an `i32` holds (not the same as placing it), moving
half of a group before finding it could not be moved, and a page shown again after it changed while it was hidden (nothing under a
hidden node is placed, so none of it can be taken as it was).

A blur layer, a drop shadow and a backdrop blur depended on the clip (a review, 2026-12-15): drawn in 7-pixel strips,
as a damaged repaint does, they were up to 67, 153 and 96 off the picture drawn whole, on both engines. Now a filter
layer's group is drawn as far past the clip as the filter reaches (`clip_grown`; the CPU engine's `push_alone` and the
GPU's `gpu_push_alone`), and only the part inside the clip is put back (`alone_back` on the CPU, `put` in `fade.wgsl`).
`effects_drawn_in_strips_are_the_picture_drawn_whole` draws blur, shadow, colour filter, cut, mask and fade layers in
strips across and down, in a rounded clip or not: bit-exact on both. A backdrop blur reads the picture, which past a
repaint's clip is not drawn yet; it stays a contract (`blur_backdrop`'s doc): a repaint takes the frosted box whole, as
the toolkit's `grown_for_frost` does.

Baselines (a review found the first, 2026-12-15): a child that fills across a row lined up by the baseline was lined up
by its height before it filled and stood at -50, above the row; now its baseline (its bottom, without text) is where
`place` puts it, as CSS's `height: 100%`. Measuring a row as tall as its children took no baseline from boxes without
text, and counted children with an auto margin across, which `place` puts by the margin: the row was not as tall as
what it placed. `tsubo::flex::lined` is the one rule both walks and `place` ask. The Taffy oracle now lines rows of
leaves up by the baseline (a row or one child, a quarter of rows): 0 trees differ over five seeds of 100 000; tests
`regression_a_child_filling_across_a_baseline_row_stands_in_it`, `regression_a_baseline_row_of_boxes_is_as_tall_as_it_places_them`,
`regression_an_auto_margin_across_takes_the_child_out_of_the_baseline`, `a_column_has_no_baseline`, and the toolkit's
`an_auto_margin_across_takes_a_child_out_of_the_baseline_when_measuring`. Rows lined up around text (nested baselines,
Taffy's first child) still have no oracle.

Large weights and shrink factors (a review found them, 2026-12-15): the flex solver's level had 8 fraction bits for
growing and 16 for shrinking, looked for shrinking only up to `1 << 24`, and multiplied in 64 bits. Two `Fill(60000)` in
a row of 100, the first held to 10, gave the second 50 (CSS: 90); a shrink factor over about 10^5 moved boxes by up to 173
px; `u32::MAX` overflowed (a panic in a debug build, a child cut to nothing in release). Now the level has 8 bits more than
the largest weight (or shrink factor times soft size) has, it is looked for up to the largest base, and the products are
128 bits, saturating. `large_weights_and_shrink_factors_give_the_same_layout` scales every weight and shrink factor of the
oracle's trees (up to `2^30`) and wants every box where it was (3615 differed before), with four `regression_` tests; the
`tree` fuzz target draws weights and factors up to the largest. Benches unchanged within noise. Children whose sizes add up
past `u32` still do not lay out exactly (what they take is summed in 32 bits), but do not overflow.

Quality pass: the flex oracle now allows what it found at 1 case in 100 000 (a pixel or three when several children are held by a least
or a most while the rest shrink) instead of skipping nothing and failing the weekly run now and then; it fails above `cases / 50 000 + 1`.
Ten seeds of 200 000 cases on both oracles pass, the `ui` fuzz target ran 400 000 more inputs with the percent bounds, `min_content` and
`safe` in it without a finding, and the first-from-scratch layout of 900 nodes is flat in a profile (the walk over the nodes, about
70 ns each; `resolve_percent` is inlined for children without a percent).

`min-content`, `max-content` and `fit-content()` for the width of a paragraph or flow: `Style::wrap_to(Intrinsic)` and `fit_content(limit)`
(two bits in `Style.flags`, no node growth), `width_min_content()` / `width_max_content()` / `width_fit_content(px)` on containers. A max-content
child is not wrapped and overflows its container as CSS does; a fit-content limit below the narrowest cuts it (CSS keeps the narrowest).

`align-content` for a wrapping flow (`Style::align_content(Justify)`, three more bits in `Style.flags`): when the flow is taller than its lines, they sit
at the start, middle or end or with the spare room shared between, around or evenly. Ignored in a grid. Mutation-checked.

Named grid areas (`Areas`, `crates/fusuma-ui/src/areas.rs`, box-model, no allocation): a template `"header header / nav main"` up to 8 by 8, and
`areas.place(&mut tree, grid, "main")` returns the column and row span to build the child with, filling empty (`.`) cells before it with spacers
so the grid's own auto-placement lands every area where the template says (areas are placed in reading order of their first cell; anything else is
an `AreaError`). A random-template test checks 500 layouts; mutation-checked. Built on the engine as it is, so `align`/`justify_items` and the
per-cell rules apply unchanged. Not done: a reactive container form (the typed tuple views fix the order of children, so it needs a keyed form).

`Style::reverse` / `.reverse()` on a container: `row-reverse` and `column-reverse` (one flag bit; positions are mirrored about the inner box, `Start` packs at
the far end, auto margins follow, and combined with right-to-left it is the usual way again). In the flex oracle (a quarter of the cases are reversed);
reversed content that overflows is skipped there, because Taffy mirrors it about all the content and browsers (and we) keep the first child at the start edge.
The fuzz run found an overflow older than the feature (`cross_px + margins` of a child as wide as a `u32`); it is fixed, tested (in a debug build, where
overflow is checked) and 590 000 more inputs found nothing.

`auto_fill(width, min, gap, max)`: the column count of `repeat(auto-fill, minmax(min, 1fr))` for the width the page has now; build the grid with it and
the columns share the room. Not done: `order` (reorder the view instead; the style has no bit left for it without growing). Dense auto-flow, `sticky`, anchor
positioning and scroll snap came after this and are described below.

`sticky` (`Style::sticky`, `Container::sticky`): a child of a scrolling column holds at the top of the window (`position: sticky; top: 0`) until the end of
the content pushes it out; it is drawn last inside the scroll and hit first, and a scroll with one is redrawn whole instead of shifted. One bit in
`Style.auto` (no node growth); unit test mutation-checked, fuzzed (250 000 inputs). Not done: sticky at the bottom or on the row axis, `sticky` in
a scrolling row, anchor positioning, scroll snap, dense auto-flow, `order`.

`snap` (`Style::snap`, `Container::snap`): a scroll column that comes to rest with the top of a child at its top (`scroll-snap-type: y mandatory`, `scroll-snap-align: start`).
When the finger lifts, the place a fling would reach is taken to the nearest top; the content is set there and the way left to go runs out as the
bounce spring does. A bit in `Style.auto`, no node growth. Not done: snapping after a wheel step or `scroll_to`, `proximity`, other alignments,
the row axis.

`dense` (`Style::dense`, `Container::dense`): `grid-auto-flow: row dense`. Each child takes the first place from the top left where its columns and
rows are free, so a small one fills the hole an earlier row left. It needs `alloc` (a table of one byte per grid row, `dense.rs`, worked out from the spans
whenever the grid is walked) and 2 to 8 columns; otherwise the grid is the plain one. The tree is not reordered: the walk takes the children in
reading order from the table, and everything after (heights, spans, stretch) is the walk it was. In the grid oracle (a third of the cases are dense, and the
oracle test fails with 3 079 of 50 000 differing when dense is switched off), fuzzed (360 000 inputs, with `check-layout`).

Anchored panels (`anchor.rs`): `Tree::popover(parent, side, align, style)`, `tooltip(parent, anchor, text, side)`, `open_on_hover(panel, anchor, delay_ms)`,
`open_popover` / `close_popover`, `set_popover_side`; in a view `hover_card(anchor_id, children).side(..).after_ms(..)`. The place is CSS anchor positioning's
`position-area` with flip fallbacks: on its `Side` of the anchor (Below, Above, Right, Left), lined up Start / Center / End, on the opposite side when only that
one fits, shifted in at last (the menu is the same code, `Side::Below` + `Start`, as wide as its anchor). The answer to "how does a child name its anchor": a
popover holds the `NodeId` of its anchor (set when it opens), which is a stable id, so no cross-node pointers in `Style`. A tooltip or hover card is not modal:
no focus, no dimming, presses go through to the page; it opens after the pointer has rested on the anchor (`hover_deadline` wakes a platform that sleeps) and
closes when the pointer is on neither the anchor nor the card (so it can move onto it). A popover cannot hang from itself or from what is in it (the fuzz
target found it). Up to `MAX_HOVERS` (8) hover links; a view that says the same card each frame does not restart its wait. Not done: touch (long press opens a
tooltip), keyboard focus opening a tooltip, arrow, a fade in, `Side` for `fusuma-ui`'s own `open_menu`.

`Style::sticky_bottom` / `Container::sticky_bottom` (`position: sticky; bottom: 0`): held at the bottom edge of the scroll window until the start of the content pulls it
down; fuzzed. The scroll container only scrolls along a column, so a sticky child on the row axis has nothing to stick to yet. In a view, `grid_areas("a a / b c", (area(T, "a", ..), ..))`
(`area` gives the column the span and row span its name covers; names in reading order, no `.` holes: for holes use `Areas` by hand). Still not done: the
cross-toolkit benchmark (postponed by choice) and looking at the tiling widget in a live window (no GUI here).

Cross-toolkit benchmark (`benches/cross-toolkit`, outside the workspace; `cargo run --release` there): the same dashboard (36 cards in a grid of 4, 902 widgets, same page
height of 1394 px in both) laid out by Fusuma and by iced 0.14 (a layout-only null renderer, as its own is built in debug only). What it says, honestly:

| | Fusuma | iced | |
|---|---|---|---|
| layout from scratch (the page gets another width) | 88 µs | 17 µs | iced 5x faster |
| a frame after one cell changed | 4.6 µs | 49 µs | Fusuma 10x faster |
| allocations of one layout | 0 | 254 | |

iced has nothing to remember between frames: its `view` builds the whole tree again (about 32 µs of the 49) and its layout is a plain recursive walk that writes nothing but a
fresh `Node`; Fusuma keeps the tree and lays out only what changed, but a layout of everything also writes rects, flags and damage for every node and handles margins,
spans, percent, baselines and the like per child (`place_in_flow` is 14 % of the samples, `set_rect` 12 %), so the case where everything changes at once (a resize) is
its weak one: 5x behind iced's walk, 1.5x ahead of Taffy. A frame in which most of a page changes is rare; a window being dragged is the common one, and 88 µs is
well inside a frame. A faster from-scratch path (a leaf fast path in `put_child`, no per-child percent and margin work for a subtree that has none, a mode
that does not record damage for a first layout) is the thing to try when it matters. iced's grid also gives every cell the same height and cannot ask the cells,
so the card height is fixed in that side of the benchmark. Not compared: text and drawing (the layout of text is the toolkit's font stack, not its layout engine), Xilem
(masonry needs a window and a font stack to build a tree), and Slint/egui (immediate mode: there is no layout to keep).

The tiling widget was rendered by the integer renderer into a picture and looked at (two cuts, one dragged: the dividers sit between the panes, the dragged one shows its
highlighted grip, the labels are in the right panes). Still not seen in a real window, on the GPU, or with a touch.

Performance pass on the from-scratch layout: damage that is already inside a piece (and inside the part that needs drawing) is not added again (`Pieces::covers`), and
`clip_to_viewports` returns at once when the tree has no scroll container (a count kept like `wrapped`; it walked every ancestor of every moved node). From scratch on the cross-toolkit
page 88 → 77 µs (iced 17), the Taffy page 67 → 63 µs, 600 wrapped 48 → 42 µs, 60 deep with a leaf change 17 → 9 µs (Taffy 138).

Tooling: the checks before a layout or toolkit commit are `just layout-gate` (`scripts/ci/layout_gate.nu`: fmt, clippy over the feature sets, release and debug tests, no_std/alloc/wasm
builds, the Nushell tests, node size; silence is a pass). The weekly oracle is `scripts/ci/oracle.nu` (seed from the date, 200,000 cases). Running the Nushell tests in the gate found three
breakages that had gone unseen: the layer rule refused `fusuma-render` depending on `tsubo` (it is now allowed below the renderers, like fonts and text), `tsubo` was
missing from the crates.io publish list (now first), and the oracle workflows lacked the system-package step. Next: the small layout leftovers (sticky on the row axis, `.` holes in reactive
areas, snap after a wheel step), and the from-scratch gap to iced if it matters (profile is flat; `Plan::solve` is about 11 %).

Rename: `fusuma-layout` is now `tsubo` (`crates/tsubo`), so it can be published and found on its own like Taffy; `fusuma-layout`, `tatami`, `shoji`, `kumiko` and `engawa` were taken or too tied to Fusuma on crates.io. The README explains the name, why integers, what is and is not in the crate, and its example is compiled as a doctest.

`tsubo` stays in the workspace for now. It is self-reliant: copied out alone (no Fusuma crate, no dependency) it builds, passes its tests and the README doctests, and builds for `thumbv6m-none-eabi`
(Cortex-M0, no FPU). To publish it on its own later: copy `crates/tsubo`, give it its own version, licence and repository fields, add CI, (it has its own Taffy oracle now, see below; the oracles of wrapping
and grids need `fusuma-ui` and stay here). `fusuma-ui` and `fusuma-render` would then depend on the published version.

`tsubo` now holds a whole row or column, and a tree walk of its own. Until now only the sharing of room (`Plan`) was in the crate and the placing of a
row or column was 300 lines inside `fusuma-ui`'s `place_children`, so nobody else could use it. `flex::Line` (axis, room along and across, gap,
`justify`, `safe`, scrolls), `flex::Child` (its `Item`, margin, auto margins, alignment, how it is sized across the line, ratio, least and most,
baseline, sticky) and `flex::Run` do that over plain values: `Sums::add` for every child, `Line::run`, then `Run::place` for every child gives a
`Placed`, which `Placed::rect` turns into a rectangle (mirrored for right to left and reversed lines). `fusuma-ui` calls it and keeps what belongs to
a toolkit (percent lengths, labels that do not stretch, the scroll offset, hidden nodes). `tsubo::tree` is the second new part: `Nodes` (children,
a measured size and a rectangle per node, about 30 lines to implement for an array or an arena) and `layout`, which lays out nested rows and columns
in two walks. It is checked against Taffy inside the crate (`tests/taffy_oracle.rs`, a dev-dependency only: 0 of 314 000 compared trees differ on
four seeds; the weekly oracle job runs it with the date as the seed) and on a dashboard of 838 boxes from scratch it takes about a third of Taffy's
time, with no allocation (`speed_against_taffy`, run by hand; machine noise is large). It recurses, so `fusuma-ui` keeps its own walk, which does not.

The oracle found a difference from CSS that the old one could not see, because its children had no padding: a box is never smaller than its own
padding (the sizes a flex container works with are those of the content box, which stops at nothing). So a fill starts from at least its padding
and is not squeezed under it, a fixed length under the padding is the padding, and what gives way when the children do not fit is weighed by its
size without the padding (`Item::rigid`, `Item::soft`). `fusuma-ui` follows the same rule now (`flex_item`); mutation-checked
(`a_fill_is_never_squeezed_under_its_own_padding` fails without it). The 7 unit tests of `flex::Line` are mutation-checked too (without `safe`
or without the sticky clamp, two fail).

Wrapping rows and grids are in `tsubo` too now (`tsubo::wrap`): `Wrap` (columns, tracks, gaps, row heights), the `Cells` trait (the children in
order, with size, margin and spans; `placed` for a caller that packs densely) and a `Cursor` that hands out each child with its place, with no
allocation. It is the code `fusuma-ui` had (`flow_next`, `grid_cols`, `flow_size`, `line_shifts`, the spans over rows), moved, so `fusuma-ui`'s
flows and grids run on it and its 200 000-case grid oracle checks it as before; the benchmarks against Taffy did not move. `tree::layout` lays out
`Style::wrap` and `Style::cols` with it, checked against Taffy's `flex-wrap` and CSS grid in the crate (`tests/wrap_oracle.rs`: 0 of 600 000
wrapping rows and 3 of 600 000 grids differ on three seeds, a pixel in a column under a child over several auto columns, the known one). A
wrapping row in `tree` breaks at its own width only when that is fixed (a measure does not know the width yet; `fusuma-ui` measures again).

`tsubo` is a layout engine of its own now: what was left in `fusuma-ui` moved, and `tree::layout` got the three things it lacked.
Moved, not rewritten, so `fusuma-ui`'s oracles and fuzzers check them as before: the search for a free place of a dense grid
(`dense::Packer`, over bytes the caller lends: a grid never has more rows than its children's row spans added up, so `fusuma-ui`
allocates that many), the template of named areas (`areas::Areas`: `step` says "a hole first" or "this area, so many columns and
rows", `fill` the holes at the end; `fusuma-ui::Areas` keeps its API and only adds the spacers), the size and place of a pinned
child (`pin::size`, `pin::rect`) and of a panel hung from another box (`anchor::place`, with `Side` and `Align`).
`tree::layout` now lays out pinned children (`Style::pin`, `at`) and dense grids (`Style::dense`; the tree lends the bytes through
`Nodes::scratch` and keeps a cell per child, and a grid with too few bytes places in order), and:
- **does not recurse.** `Nodes` has `parent` and `rect`, and both walks go from a node to its child, its sibling or its parent. A
  tree 200 000 boxes deep is laid out on a 64 KB stack (`a_tree_of_any_depth_is_laid_out_on_a_small_stack`).
- **lays out only what changed**, for a tree that keeps a `tree::Dirty` (a byte) per node (`Nodes::dirty`, `set_dirty`; without
  them, all of it each time). `tree::mark(tree, id)` says a node changed (`OWN` on it, `BELOW` on every node above). The
  measuring walk goes down only through marks; a node that changed has its children placed, and so has the parent of a node
  that changed or came out another size (`PLACE`), and nothing else. A box that only moved, with no mark in it, takes what is in
  it along (`carry`: the rectangles are moved, no style is read), unless an edge of it or of its padding is at the limit of an
  `i32`, where positions are held (found by the fuzzer in two minutes; `regression_a_box_whose_padding_reaches_the_limit...`).
  A tree with no mark at the bounds it had is not looked at. `tests/walk.rs` changes random trees (rows, columns, wrapping
  rows, grids dense or not, pinned boxes) at random 2 700 000 times on three seeds and gets the places and the marks of a layout
  from scratch every time, with 75 % of the placings saved; every rule is mutation-checked. On a page of 1 601 boxes: 75 us
  from scratch, 3 us for a text that changed in its card (the page still adds up its 400 cards), 25 us when the first card grows
  and the 399 under it move.
- **is fuzzed** (`fuzz/fuzz_targets/tree.rs`, picked up by `fuzz_all.nu`): any style with sizes up to `u32::MAX`, any tree of up
  to 40 nodes, changed and laid out in any order at any bounds; overflow panics, and every layout is compared with one from
  scratch. 480 000 runs clean after the fix above.
- **wraps a row at the width its parent gives it.** A wrapping row without a fixed width (a fill, a percent, stretched across a
  column) is measured as one line, placed, measured again at the width it got and what is under it placed again, as `fusuma-ui`
  does for its flows. One whose width the styles above give (`width_given`, `Dirty::FLOWS`) is measured once, at that width; the others are measured again whenever anything is (`Dirty::SOFT` stays on them and above, to find them). Against Taffy's
  `flex-wrap`: 0 of 500 000 columns of wrapping rows differ on four seeds; dense grids are in the grid oracle (Taffy's
  `grid-auto-flow: row dense`), which fails without the packing.
From scratch the dashboard of 838 boxes went from 28 to 30 us (Taffy 90): the flags and the pin of each child are looked at.

What a container asks for by its content (`flex::Extent`) and where a child sits in the line of a wrapping row (`wrap::in_line`)
were written twice, in `tree.rs` and in `fusuma-ui`; both call the one in `tsubo` now.

**Two walks, and that is the design.** `fusuma-ui` walks its own tree and asks `tsubo` to work out each container (`flex::Line`,
`wrap::Wrap`, `flex::Extent`, `dense::Packer`, `areas::Areas`, `pin`, `anchor`); `tree::layout` is the walk for a caller without a
toolkit. The toolkit's walk does what belongs to a toolkit: it measures widgets and text whose height follows its width, scrolls,
sticks, hides nodes, hangs menus from widgets, places overlays and records damage as it places. Taffy is used the same way (its
algorithms lay out one container and call back into the caller's tree for each child; `TaffyTree` is one such tree), and in
Masonry every widget lays out its own children. Making `fusuma-ui` a caller of `tree::layout` would move scroll, sticky, hidden
nodes, right-to-left and overlays into `tsubo`, or behind hooks, and turn each 64-byte style into `tsubo`'s on every visit: more
in the engine, slower, nothing gained.

**Considered and not done: positions relative to the parent, with a compose pass** (Taffy, Masonry). A box that moves would change
one rectangle and `carry`, `KEPT` and the held positions at the limit of an `i32` would go. But Taffy and Masonry draw whole
scenes on a GPU; here the damage of each node, in screen positions, is what keeps a redraw small on a chip, and a compose pass
would walk the moved subtree for it anyway. `Node::rect` is read as a screen position in some 340 places, a second rectangle is
16 bytes more per node, and a change costs 3 us of a 16 ms frame as it is. To look at again only for `tree::layout` alone, if a
user of `tsubo` asks for it.

Step 1 is done.

**A box is never smaller than its padding** (`fusuma-ui`). The children of the flex oracle had no padding; with it (one in four,
up to 12 px a side) 2.4 % of the cases differed from Taffy: a fixed length or a most under the padding won, where CSS and Taffy
make the box as big as what is around its content. `measure` and the bounds a child brings to its line hold it now (`over_padding`).
0 of 600 000 cases differ on three seeds; a unit test for both directions; and the `ui` fuzzer has an op (`padded`) that puts four
padded boxes with any length, most and shrink in a row or column of any room and requires each to be no smaller than its padding
and to begin after the one before (without the fix it fails in seconds).

**A group that is open when the GPU picture is read** (`fusuma-render-vello`). Only that backend keeps a scene between reads: it
ends open groups and clips for the render and begins them again, each under the transform it had. The shared suite never reads
inside a group, so nothing checked it. A test does now (a clip and a half-strength group, moved on since, a read in the middle);
giving the group back at full strength, or under the transform of the moment, fails it.

**`tsubo` can be published on its own.** It stays in this repository (one place for the oracles and fuzzers that check it against
`fusuma-ui`) and takes the workspace version, but has its own description, keywords, categories, readme and licence file, and
the name is free on crates.io. `scripts/ci/tsubo_alone.nu`, run by the quality gate on both hosts, packs it as crates.io would get
it, unpacks that outside the workspace and there requires: no dependency at all, the fields and files crates.io shows, its tests
and Taffy oracles passing, and a build for a Cortex-M0+. It is first in the publish list, so the next release tag puts it there.
- [x] **Gallery: Effects page** (`examples/gallery`, 22 pages now): a linear, a three-stop rounded and a radial gradient, a dashed curve (`Canvas` gained `stroke_path_dashed` and `draw_shader`) and an animated `ShaderBox`; test `the_effects_page_draws_its_swatches_and_its_shader_moves`. Not on a page yet: images and anchors, backdrop blur.
- [x] **Board detection reads the firmware**: when chip and flash size fit several boards, `showcase.nu detect` looks for a board name in the apps on the board (`board_in_image`, longest name wins) and asks for `--board` only when none is there. Flashed and timed on the Waveshare S3 2.06 watch (gallery, ota_0). Note: a first-time board with only its factory app still needs `--board`.
- [x] **`Surface::Gradient(Fade)`**: a container background that fades down the box, from the theme's own colours (`Fade::Sheen`, `Primary`, `Tone(t)`; `Theme::fade_ends`, `Theme::gradient`). `surface()` gives the first colour, `text_on` the text colour of it. Tests: `a_gradient_surface_fades_from_its_first_colour_to_its_second_down_the_box`, `text_on_a_fade_is_the_text_of_its_first_colour` (3 mutants killed). Shown on the Effects page.
- [x] **Gallery on a watch: designs and palettes are rows of the dropdown** (no palette tile any more): the header button names the palette (`Washi · Dark`), the dropdown has Dark/Light and a scrolling list of the two designs (Cyberdeck too) and the palettes of the design that is on; built only while open (the node budget). Test `on_a_watch_the_designs_and_palettes_are_rows_of_the_dropdown_not_a_tile`.
- [x] **Backdrop blur on Vello** (CPU and GPU, `fusuma-render-vello-common`): `blur_backdrop` renders the picture so far, reads the area back, blurs it with the same window as the integer renderer (`fusuma_render::blur_passes`, `BLUR_REACH`) and draws it again through the rounded clip; areas over 4 M pixels say `false`. Tests: 5 in vello-common (flat, edge, columns, rounding, ends), 3 in vello-cpu (against the integer renderer within 24 steps, in a clip and a translation, nothing/off-surface, see-through); 6 mutants killed. Cost: a render of the whole scene per blurred box.
- [x] **`Surface::Frost`**: a container whose background is the page behind it blurred (`blur_backdrop`, radius 6) with the card colour laid over at 140/255; where nothing can blur it is 245/255 (nearly solid). `paint_frame` grows every drawn part to take in the whole frosted box it touches (`Tree::grown_for_frost`, up to the number of nodes), so the blur never reads its own earlier picture, even through long overlapping chains. Tests: seam blurred/solid, change behind the glass equals the full picture, growth (chain, order); 7 mutants killed. On the Effects page (a pinned card; the gallery has a default `box-model` feature, a chip build leaves it off).
- [x] **Gallery: Images page** (`Fit` and `Anchor`, eight boxes with one 32x20 picture made in a `const fn`); test `the_images_page_shows_one_picture_filled_and_placed_eight_ways` (mutation checked).

- Gallery: a Long list page (2 000 rows from a pool, rows follow the text size, a request answered 1.2 s later with a spinner). 

- [x] **Gallery: Interaction page** (combobox, draggable lanes with drop targets, tiling panes, grid areas, animate/present/flipping, a virtual list); test `the_interaction_page_suggests_cities_moves_tasks_and_cuts_panes`.
- [x] **Framed gallery no longer scrolls the host page**: the web host focuses with `FocusOptions::set_prevent_scroll(true)` (`focus_quietly` in `examples/showcase-web`).
- [x] **`gpu_available`** also asks for a device, not only an adapter (a machine can list an adapter and still refuse a device); the test `the_availability_check_agrees_with_making_a_renderer` caught it.

- [x] **From Dodai, first batch** (`reactive/extra.rs`, catalog entries, Pickers page, tests in `reactive_extra.rs` and the gallery): tag field, one-time code, range slider, swatch picker, file drop, command palette, side sheet (`Tree::side_sheet`, `Sheet::{Bottom, Left, Right}` in `Kind::Dialog`), markdown (headings, bullets, fenced code, paragraphs; no inline marks). Survivors reported: none left in these; `file_drop` and `markdown` were not mutation-checked.
- [x] **Spinner at a steady speed**: the turn is kept in tenths of a degree with the remainder carried (`Tree::spin_rest`), so an 8 ms frame no longer drops 0.8 tenths each time (it ran about 3% slow and uneven); test `a_spinner_turns_a_whole_turn_a_second_at_any_frame_rate_not_a_little_slow`. Browser frame time measured: median 8.3 ms, p95 9.3 ms (120 Hz).
- [x] **Corner lines are optional and follow the corners**: `decor.ticks` in the system TOML (0 = off, on by default in Cyberdeck), `Theme::with_ticks(arm)` at run time, a "Corner lines" row on the gallery's Shape page (Design / Off / Short / Long). On a round corner the highlight is now an arc that follows the curve with arms along both edges (`decor::ticks` takes the `Corners`); square corners keep straight arms, cut and scooped ones none. Tests in `cyberdeck.rs` (arc, off, resize; two mutations killed). Not done: a highlight along a cut corner's diagonal.
- [x] **Dodai second batch**: `tooltip` and `rich_tooltip` (a `hover_card` above the anchor after 400 and 600 ms), `number_stepper` with `stepped` (saturating, no button at an end), `navigation_drawer` (a left `side_sheet` with a rail). Catalog entries, a "Tooltips and number" card and a drawer button on the gallery's Pickers page, tests in `reactive_extra.rs` and the gallery (mutations killed: delays, side, range ends, sign, side of the sheet). Still missing: context menu (needs the pointer position as an anchor), shimmer, and the chart kinds.
- [x] **Fusuma gallery polish (P2/P4)** (`aa2c1e3`, `dcc7de6`, `26e501a`, `1e0dad6`, `219be9a`, `c5b5e5e`, `7153217`): tonal secondary buttons, quiet field edges, token-derived gallery panel spacing and typography, matching tiles and density-sized OTP boxes. The gallery pixel-literal guard has explained demo exceptions. Nested components, OTP's theme opt-in and the no-box-model heading inset remain in `plans/POLISH.md` P5; Data scrolls and a theme-switch paragraph-size discrepancy is known. The requested 48 Fusuma renders, regressions, release workspace, clippy, design check and layout gate passed.
- [x] **Glass backdrop and panels (G1)** (`b0857de`, `6bbce95`, `ce6ca35`, `1e0dad6`, `219be9a`, `c4868c8`): `Backdrop` is opt-in on a tree; the Glass gallery chooses deterministic colour blobs. Glass cards saturate and blur the picture under them, then use a contrast-floor tint, directional 1 px edge light and a faint inner glow. The CPU saturation matrix and GPU pass agree bit-for-bit on Metal. The 232/255 floor gives a minimum 9.000:1 body and 3.087:1 control contrast in the black/white backdrop regression, but nested cards show only a subtle scene. Retained idle frames are reused; a damaged pane is reblurred rather than cached independently. A live-slot scan includes panes after deletions, and scroll shifts are refused over a stationary scene or frost. GPU/CPU timings, visual observations and gate evidence are in `plans/POLISH.md`.
- [x] **Fusuma effects** (`crates/fusuma-ui/src/fx.rs`, `effect(FxSpec)` in the reactive layer): one widget with a `FxSpec` that is all configuration. **Shimmer** (Dodai's busy band, now with period, band width, direction right/left/down/up, strength, light colour, corners), **scanlines** (CRT lines every n px plus a rolling bar; for Cyberdeck), **glow** (a lit, breathing edge; Cyberdeck) **aurora** (two drifting colour discs; for Fusuma's calm glass), **chase** (a spot with a tail running around the border, Dodai's border chase) and **glint** (a slanted clear-coat band sweeping across). Integer arithmetic, a clock that wraps, no frames asked when the period is 0, round corners cut with `clip_path` where the renderer can. **Frosted glass is configurable**: `decor.frost_blur` / `decor.frost_tint` (TOML `[decor]`, generated), `Theme::with_frost(blur, tint)`; blur 0 is clear glass, a tint of 255 is solid; where nothing can blur it stays nearly solid. Gallery Effects page: shimmer way and speed, frost blur and tint. Mutation-checked (sweep speed, direction, scanline gap, glow breath and falloff, tick stop, pack of the light, frost tint and no-blur cases). One mutant survived: the mirrored motion of the second aurora disc (only checked that the discs move). Not done: the Dodai light effects beyond shimmer (volumetric lights, textures), a shimmer on the busy button itself, bloom, a CRT curvature/chromatic shader.
- [x] **Effects, second round** (`fx.rs`, `fx_tex.rs`): `FxKind` now has 20 kinds. **Loading** (`loading(width, height)`): the design's own busy placeholder: a chase around the border where `decor.chase_loading` is set (Cyberdeck), a quiet white shimmer elsewhere. The **chase follows round corners** (`border_point` walks straight parts and quarter arcs, so the spot goes round the curve; tested for continuity and for staying inside the arc). From Dodai's `dodai-fx`, in integer form: **depth** (inner shadow), **brackets**, **rim** (lit from the top left), **sheen** (crosses 45 % of the turn, then rests), **glitch** (split colour and slices, a 260 ms burst per turn) and the textures **hatch, crosshatch, grid, dots, stripes, checker, hazard, snow**, all capped by a shape budget so a big surface stays cheap. Light effects play on a tinted card with two bars of "text" so edges have something to frame. Mutation-checked (11 mutants killed after tightening three survivors: checker parity, inner shadow falloff, rim left edge). Not ported: Dodai's remaining ~25 textures (halftone, dither, circuit, carbon, brushed, houndstooth, hex mesh, rain, radar, wiring, chip die, data stream), ripples, neo-brutalism blocks and tape, material tint and wash, clear-coat gloss on a full surface, a loading state on the busy button itself.

- [x] **Gallery sidebar follows Dodai's split:** Foundations holds only tokens (Foundations, Shape, Elevation, Typography, Icons, Motion); Effects (gradients, glass, light, shaders) is its own section, as an optional layer over the tokens. The new Motion page draws 9 easings and 3 springs as graphs with a dot on the frame clock (`examples/gallery/src/motion.rs`, 3 tests, spring mutant killed). **Not done:** FLIP and decay demos, collapsing categories, per-page section jumps, an Icons family tree.

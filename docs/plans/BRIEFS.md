# Worker briefs for the rest of the two outside reports

Source: `DEPENDENCY-AUDIT.md` and `ENGINE-COMPARISON.md`. Release only when every brief below is done, waived in writing, or marked "needs hardware".

## Shared rules (paste into every worker task)

- Repo `/Users/EBEMXC4/Projects/fusuma-labs/fusuma`. Read first: the fusuma skill, `docs/plans/README.md` (rules of work), the two reports, `NEXT.md`.
- Own worktree `/tmp/sumie/wt-<name>`, branch `<name>`, `CARGO_TARGET_DIR=/tmp/sumie/<name>`, `CARGO_BUILD_JOBS=3`, `CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_RELEASE_DEBUG=0 CARGO_INCREMENTAL=0`. Long runs through `/tmp/sumie/guard.sh 12000 4000 <cmd>`. Delete the target when a package ends. Pause only below 12 GiB free.
- The only banned staging path is `docs/screenshots`. Plan and ROADMAP rows are updated in the same commit as the change.
- Verify each finding against HEAD first. Failing `regression_` test first. Say so when a finding is wrong.
- Small conventional commits, staged by path. Push with `git fetch -q origin main && git rebase -q origin/main && git push origin HEAD:main`. Never force-push main.
- Gates: `cargo fmt --all`; clippy `-D warnings`; release workspace tests; `nu scripts/ci/quality_gate.nu` before renderer commits; `just layout-gate` and `walks_agree` (seeds 7/1/99/1234/31337, `ORACLE_CASES=40000`, features `box-model` and `box-model,alloc`) for layout; `nu scripts/design.nu check`; mutants on changed lines.
- Never loosen a tolerance. Node stays 224 bytes. Keep no_std and no-alloc. CPU and GPU stay in parity. Pictures stay byte-identical unless the brief says otherwise. Taffy and Vello stay dev oracles.
- Benchmarks: alternate old and new binaries (AB/BA, at least 15 rounds), report median, p95 and the paired ratio, and the load caveat. No number, no claim.
- No publishing, tagging, version bump or release workflow edits. Report at most 12 lines per package.

## Lanes (file ownership, so workers do not collide)

| Lane | Owns | Briefs |
|---|---|---|
| Engine | `crates/sumie`, `crates/fusuma-render`, `crates/vello-oracle` | S-A, S-C, S-D (in `/s-engine`), then R1 to R5 |
| Layout | `crates/tsubo`, `crates/fusuma-ui/src/layout*.rs`, `dense.rs` | in `/t-layout`, then L1 to L6 |
| Product | `crates/fusuma-ui`, `crates/fusuma`, `crates/fusuma-platform-*` | U1 to U4 |
| Hosts | mobile example crates, `scripts/` | in `/m-ios`, `/m-android` |

Run at most four workers at once, one per lane.

## Engine lane

**R1 (S-A) Profile the losing pages.** Instrument `Gpu::draw_sprites`, `put_drawn`, `path_mask`, `atlas_room`, `gpu/shade.rs` and CPU `rasterize_in` with counters (submits, runs, uploaded bytes by kind, clipped area, fallback pixels by reason, glyph and path misses, edges, masks, peak temporary bytes). Sample at frame boundaries only (`Gpu::sent()` flushes). Compare dark Data against light Data, Cyberdeck Charts and List against flat decor on identical data. Counters behind a feature or `cfg`, zero cost off. Done: a written trace attributing each remaining loss to a cause, in `ENGINE-COMPARISON.md`. No renderer change in this brief.

**R2 (S-E) Dynamic vector scenes.** Only if R1 shows path work dominates. `path_mask` hashes paths even on cache hits. Add immutable path handles with revision invalidation, keep the slice API. Scenes: pan, scale and rotate, morphing curves, dashes, deep clips, large SVG or map. Goal: within 1.5x of Vello on those scenes before claiming it. Keep the tiny-shape fast path.

**R3 (W3 + S-F part) Asymmetric shadows.** Unequal corner radii shadows: conformance and damage bounds first, then CPU, then GPU. Cases: asymmetric, zero radius, clipped, animated. Uniform corners keep today's pixels byte for byte.

**R4 (W7 + W9) Shader and text correctness.** (a) Count how often `TextShader` falls back, then a WGSL path for the compatible subset, with CPU pixel parity and cold-compile cost reported apart. (b) W9: split the two pins (`cpu/icon.rs:434` translucent stroke overlap, `cpu/transform.rs:892` premultiplied rounding), derive expected pixels independently, record any intentional difference. (c) Transforms: `cpu/transform.rs:381-400,907` caps scratch at 4096 px; test far edges at 4095/4096/4097 against smaller reference slices and tile only scratch-dependent paths.

**R5 (S-F rest) Bitmap emoji and extras.** CBDT and sbix next to COLR. Optional features (Kawase backdrop, glow, animated border) only opt-in, never changing reference pixels. Deep GPU clips: stop the CPU fallback rounding difference or document and test it.

## Layout lane (after `/t-layout` finishes its five commits)

**L1 Logical edges and RTL.** Inline and block edges, four insets, mirrored rows, grid placement, start and end margins, overlay anchors. Direction is not child reversal. Keyboard order explicit. Test Arabic and Hebrew with mixed LTR controls.

**L2 Precise sizing preset.** Opt-in CSS defaults (shrink 1), definite versus indefinite sizes, `fit-content`, box sizing, bounded `clamp`, typed fixed-point lengths, one rounding policy. Legacy mode keeps the pinned wrapped 50 percent behavior.

**L3 Responsive grid.** `minmax`, explicit row tracks, intrinsic and fraction distribution, then `auto-fill` and `auto-fit` with empty-track collapse, line placement and negative indices. Reuse `areas::auto_fill`. Capacity: wider occupancy and track scratch from the caller with a diagnostic on fallback (today spans must lie in columns 0 to 15, explicit tracks max 8). Expose why a span was reduced.

**L4 Flex and overflow.** Wrap-reverse and line alignment, scrollable extent apart from paint overflow, first and last baseline. Test focus, sticky and clipped children in both walks.

**L5 (D4 + T-B + T-C) Evidence and shared rules.** W4 isolated benchmark and W5 Taffy scoreboard per `TSUBO.md`: matched, exact, rounded, unsupported, skipped, failed counts per family, 15/16/17-column crossings, dense versus ordinary, fractional percent, wrapped grow and shrink, both walks. Rerun the 43 A11b timeouts in isolation and report them apart. Extract shared sizing and rounding functions between `tsubo::tree` and `fusuma-ui/src/layout.rs`, one discrepancy and one test per change. Count style loads and `Child` rebuilds, reuse measured paragraphs by revision. Never widen a tolerance.

**L6 (T-A rest + engine E5) Adversarial packing and settle rounds.** `dense.rs:place` row probes under persistent narrow holes: one earliest row per width, compare with brute-force first-fit on random tiny grids, counters for CI, 4x nodes at most 6x time. Soft-wrap settling stops after two extra rounds (`tree.rs:774`): generate deep percent, ratio and wrap cases, detect oscillation, define a deterministic fallback. Scratch large, short, large: say whether stale `Nodes::cell` is observable.

## Product lane

**U1 (D6 P7) Composed dimensions.** The guard lists 38 legacy lines. Migrate or justify each against theme tokens; check default and Material 3, theme switch, hit regions; keep the guard.

**U2 Scroll anchoring and virtual list.** Prefix index for measured heights, estimated extents, stable anchor keys, insert above the viewport without a jump, O(log n) lookup. Lists first, grids later.

**U3 Anchor fallback and layout change stream.** Ordered anchor fallbacks scored by visible area, safe area, IME occlusion, previous choice, no resize oscillation. Optional layout-to-render change visitor (stable id, old and new bounds, movement kind), no allocation, no renderer dependency in tsubo. Needs the Layout lane quiet first.

**U4 Container adaptation and shared track groups.** Prototype only after L1 to L4, as a measured design note with a small slice.

## Needs hardware or a person (not blocking, recorded as "unverified")

- Phone OS clipboard across apps, resume and focus (needs the iOS and Android hosts running, then manual checks).
- E-paper panel qualification: partial and full refresh, sleep and wake, ghosting on a named panel.
- Real browser focus, IME and screen reader (E4 left these waived).
- Linux desktop shell (`DESKTOP.md`), real GPU adapters other than Metal, a real MCU timing run.

## Release gate

Release when: Engine R1 to R5, Layout L1 to L6, Product U1 to U4 are done or waived in this file, both mobile hosts build and show a screenshot, CI on main is green, the mirror job is green. Bump with `just release <version>`.

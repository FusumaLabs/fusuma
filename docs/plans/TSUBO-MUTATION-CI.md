# Tsubo and Sumie mutation coverage

**Status: implemented, not yet hosted-qualified.** The 32-job weekly shard block,
PR diff path, exclusion handling and receipt aggregator have not run on GitHub.
No mutation results or whole-engine coverage are claimed by this document. The
lane is advisory and not a required PR check. The existing job name is retained
for dispatch compatibility. It runs only on throwaway GitHub-hosted runners;
Gitea explicitly reports unavailable. No public PR ever uses a self-hosted host.

## Profiles and coverage boundaries

Each profile runs `--lib` unit tests with `--no-default-features`:

| Profile | Selection | Features | Important limitation |
| --- | --- | --- | --- |
| `tsubo` | `crates/tsubo/src/**/*.rs`, except `kani_definite_fill.rs` | none | Kani-only harness is handled separately; integration, walk and Taffy tests are **not** mutation-tested here. |
| `sumie-core` | Sumie Rust sources except GPU, `cpu/text.rs`, `cpu/text/**` and `cpu/icon.rs` | none | `alloc`/GPU-gated code in otherwise selected files is not exercised by this profile. |
| `sumie-text-icons` | All Sumie Rust sources except `gpu/**` | `text,icons,bitmap-color` | `auto.rs` and other GPU-only branches compile out. The integration font/Vello oracles are not mutation-tested. |
| `sumie-gpu-unit` | All Sumie Rust sources | `gpu-profile,icons,bitmap-color` | GPU-feature unit tests, not required-adapter integration tests, WGSL mutation or physical GPU/presentation evidence. An adapter-dependent unit may skip: a pass does not imply the GPU branch ran. |

Union of source globs includes all current engine Rust modules except the Kani
harness; inclusion in a selection is **not proof** every line has a mutant,
compiles in that feature set, or has an effective test. Cargo-mutants generates
its own candidate set and excludes some Rust syntax. Four shader files are outside
cargo-mutants' Rust scope: `gpu/{blur,fade,quad,sprite}.wgsl`. Tests, generated
assets, external libraries, non-default `icons-all`, browser-specific `webgpu`,
integration tests, system and physical-hardware behavior are also outside this
lane. Those limitations must remain in any report; use separate correctness,
physical GPU and performance work for those claims.

## Selection, bounds and receipts

* On Tuesday, the four profiles each run eight of **64** deterministic shards.
  The UTC Unix-week modulo eight selects the block, covering all 64 on a stable
  source/tool selection over eight weeks. Because `main` and its mutant ordering
  may change during that time, eight weekly passes on different commits **do not**
  establish full coverage of any one revision. Capture the full 64 on one exact
  source with controlled separate runs before making that claim. One block is
  32 jobs, at most four concurrently, each capped at 90 minutes, one mutation
  worker, two Cargo build jobs, test timeout 120 s and build timeout 300 s.
  A shard above 250 mutants fails closed: increase the split rather than silently
  dropping work. First hosted runs determine whether these limits are practical.
* `workflow_dispatch` requires exact full `expected_sha` and distinct ancestor
  `base_sha`, computes `git diff --unified=0 base head` across both engine source
  directories and runs all eight changed-line shards in each profile. A PR event
  can use its exact merge SHA and base the same way, but the job stays disabled
  unless the repository owner sets `MUTATION_PR_ENABLED=true` **after** reviewing
  hosted runtime, costs and results. The disabled job is not a pass. Never make
  it required until the baseline and survivor policy are qualified.
* Pinned cargo-mutants 27.1.0, Rust 1.100.0 and Nushell 0.116.1 use fetched,
  locked dependencies offline for the tests. Each nonempty shard first runs a
  separate unmutated test baseline and then cargo-mutants' own baseline. A green
  selected shard requires every selected mutant caught; timeout, missed,
  unviable, build/baseline error and partial/cancelled runs are separate failures,
  **not** caught mutants. Zero selection is explicitly `NO_MUTANTS_SELECTED`, not
  evidence of test quality.
* Each shard uploads provenance (exact SHA, feature profile, shard), diff in
  changed mode, selection JSON, exclusions, baseline status/logs and full
  cargo-mutants outcomes/logs even on failure when the runner can upload. The
  summary job requires all 32 distinct profile/shard receipts at the expected
  SHA and correct mode, one contiguous eight-shard block, and at least one
  mutant selected across the block. Missing, mismatched, duplicate, failed or
  all-empty receipts fail; cancellation can prevent receipt upload. Summary
  success describes **this block only**. Artifacts expire after 14 days; retain
  external receipts if longer auditability is needed.

## Reviewable equivalent-mutant exclusions

`ENGINE-MUTANT-EXCLUSIONS.json` starts with **no exclusions**. An entry must name
the exact profile and full cargo-mutants `name`, explain the invariant and why
the mutation is equivalent in `reason` (at least 30 characters), and give a
review/issue reference. It must include the 40-hex Git blob ID of the exact source
file as `source_blob` and SHA-256 of cargo-mutants' exact `diff` string as
`diff_sha256`. A reviewer should inspect the source, diff, test logs and actual
unreachable/equivalent argument before approval; a timeout or difficult survivor
is not equivalent. The helper confirms each entry matches exactly one current
mutant and both hashes; duplicates, stale entries and unknown profiles fail
closed. Excluded names are literal-escaped and anchored rather than broad regexes,
and every shard preserves its applicable ledger entries as `exclusions.json`.
Approval metadata is not a machine proof of equivalence; each exclusion remains
visible and reviewable. The metadata and logs must not be reported as a caught
mutant. A changed source requires re-review, even if the mutant's name survives.

## Reproduction

Once the workflow reaches the default branch, dispatch against a ref with the
exact intended source:

```text
gh workflow run mutation-tsubo.yml --ref <ref> -f expected_sha=<full-head> -f base_sha=<full-ancestor>
```

A single local shard, in a clean disposable checkout with adequate free space,
pinned tools and pre-fetched dependencies:

```text
nu scripts/ci/mutation_tsubo.nu changed <head> <base> sumie-text-icons 1 0 /absolute/new/output
```

For `schedule`, give an empty base and an explicit group 0–7. The helper does not
install tools. Never run mutation builds in the dirty primary worktree. No
baseline, mutation execution or hosted cost measurement ran for this change.

## Selected geometry boundary campaign

`Rect::inset_by` formerly clamped each left/top `u32` inset to `i32::MAX`
*before* adding the signed origin. Thus an inset of 2³¹ from `i32::MIN` returned
-1 rather than 0. The calculation now adds in `i64` and clamps the result; width,
height, empty-rectangle behavior and the `no_std` API are unchanged. The new
regression exercises both axes, offsets beyond 2³¹, and upper saturation; a
10,000-input test checks a separately widened integer reference and requires
nonempty cases.

On the local host, the previous implementation failed the named regression;
the corrected standalone Tsubo suite passed 187 tests. Host, `thumbv6m-none-eabi`
and `wasm32-unknown-unknown` standalone library builds passed with warnings
denied. In a disposable source copy, eight selected production mutations were
compiled and run against exactly one named regression at a time: addition to
subtraction, result min to max, premature per-inset clamp (independently for x
and y), and the width/height empty boundary `>=` to `>`. All eight were caught;
none was unviable or timed out. The local receipt is
`/tmp/sumie/mutation-geometry-campaign/outcomes.json`. This manually selected
campaign is not an exhaustive `cargo-mutants` run or hosted receipt. Cargo,
workspace/feature gates, fuzzing and timing were not run for this slice.

## Retained-grid unit regression

`retained_grid_mutation::retained_grid_ratio_relayouts_parent_after_descendant_change`
mirrors the seed-42 integration regression in the `--lib` scope used by the
Tsubo profile. It checks shrink and restore against a fresh tree when a grid's
ratio keeps its measured width fixed but its placement minimum changes. A local,
compiled manual mutant removing the `grid_min_changed` parent placement mark
was caught (retained width 291 rather than 79). This one mutant is not a hosted
shard result or a claim that the entire invalidation path is mutation-covered.

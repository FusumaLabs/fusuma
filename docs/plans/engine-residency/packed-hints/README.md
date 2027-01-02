# Packed dense hint set (Tsubo `dense`)

The [experimental patch](prototype.patch) has zero context lines. In a disposable worktree pinned to `2cedf343`, run `git apply --unidiff-zero /path/to/prototype.patch`. Do not apply it to another revision without review. Production Tsubo is unchanged.

UNTRIMMED RECEIPT — untracked, not part of the patch. The patch is `crates/tsubo/src/dense.rs` only.

- Worktree: `/private/tmp/f12-packed-hints`, detached at `2cedf343` (`origin/main`).
- Model: one retained place per footprint in play, pinned by
  `incomparable_footprints_need_one_retained_entry_each` (added in `110a3aaf`; base `c9edf5c5`).
- Scope: `tsubo::dense::Packer` alone. No `Node`, `Track`, `wrap`, `tree` or `fusuma-ui` change.
- Environment: `CARGO_TARGET_DIR=/tmp/f12-target-packed-hints`, `CARGO_BUILD_JOBS=2`,
  `CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_INCREMENTAL=0`; target dir removed after these receipts.

## What changed

`floor`/`older`/`previous` (three `(u32,u32,u32)` tuples, 36 bytes) became one set of eight packed
places (`Hint`, 32 bytes):

- word = columns 1..=31 (5 bits) | rows 1..=255 (8 bits) | row 0..=`2^19-1` (19 bits); a zero word is
  an empty slot. One representation serves both paths, so no union or `unsafe` (the workspace forbids it).
- `bound(span, rows)` = the furthest row of a kept place **contained in** the query (span ≤ and rows ≤).
  Sound: a search that failed to find room for `s × r` at row `h` proves no containing footprint fits
  before `h` either; occupancy only grows.
- `remember` keeps the frontier exactly as the tested model does: a kept place that already bounds the
  new footprint makes it add nothing; a kept place the new one contains and reaches at least as far is
  dropped; the rest keep oldest-first order; a full set evicts the oldest.
- **1-row fast path**: `start_narrow` consults the set only when `rows > 1`; a one-row child of a ≤8-column
  grid takes `max(from, blocked[span-1])` exactly as before. `blocked` still only advances through rows a
  one-row search rejected (a tall child's failure says nothing about a short one). The wide path (9–16
  columns) has no width prefix, so it consults the set for every child — including one-row ones, as the old
  `previous` hint did.
- **Authoritative fit**: the set only ever supplies a lower bound for where the scan *starts*; the scan,
  the occupancy write and the failure (too few rows → `None`, no bytes written, no hint changed) are the
  code they were. Verified against independent first fit below.
- **Unrepresentable fields bypass, never truncate**: a span > 31, rows > 255 or row > `ROW_MAX` is not
  packed and the place is not kept (`Hint::pack` → `None`). Truncating a width/height would claim a bound
  for a footprint that was never rejected.

## Sizes (same probe, both revisions)

`#[path = "...dense.rs"] mod dense;`, `rustc --edition 2024 -O` (host) and
`rustc --target thumbv6m-none-eabi --crate-type staticlib --emit=asm` with a
`#[used] static PACKER_SIZE: [u8; size_of::<Packer>()]`, then `.size PACKER_SIZE`:

| target | before (`2cedf343`) | after |
|---|---:|---:|
| aarch64-apple-darwin (64-bit) | 80 | 80 |
| thumbv6m-none-eabi (32-bit) | 76 | 72 |

Memory-neutral on the host and 4 bytes smaller on the chip; the probe is not built with `cfg(test)`, so
the test-only `visited: usize` is excluded (88 in both revisions when it is compiled in).

## Row visits, same workloads, both revisions (deterministic, no timing)

Harness `/tmp/f12-size/visits.rs` (source in the appendix) compiled twice against copies of the module at
`2cedf343` and after the patch, with `visited` made public and unconditional in both copies. 6,400 children
each, same three seeds, checksum over every place. **Checksums identical in all 36 (workload, columns)
pairs** — the placements are unchanged. Visits:

| workload | 4 cols | 5 cols | 8 cols | 9 cols | 12 cols | 16 cols |
|---|---:|---:|---:|---:|---:|---:|
| `small` 1×1 | 6,406 → same | 6,406 → same | 6,406 → same | 6,406 → same | 6,406 → same | 6,406 → same |
| `repeated` 1×3 | 11,208 → same | 10,248 → same | 8,808 → same | 8,541 → same | 8,007 → same | 7,608 → same |
| `contained` 1×(2..4) | 18,669 → 15,471 | 13,665 → 13,234 | 11,474 → 10,672 | 6,839,114 → 10,672 | 5,131,736 → 9,074 | 3,850,938 → 8,670 |
| `three` 3×2 2×3 1×4 | 9,873,681 → 34,142 | 7,589,959 → 27,746 | 4,869,284 → 20,188 | 12,713,728 → 18,314 | 9,548,115 → 15,345 | 6,841,599 → 12,808 |
| `four` 4×2 3×3 2×4 1×5 | 23,011,281 → 63,982 | 8,563,211 → 49,066 | 10,234,425 → 32,012 | 19,924,447 → 31,294 | 13,794,600 → 23,634 | 9,998,848 → 18,891 |
| `eight` 1×9 … 9×1 | 33,601,220 → 118,328 | 38,810,424 → 127,592 | 30,090,933 → 156,699 | 50,299,773 → 132,045 | 37,885,123 → 101,019 | 29,841,814 → 80,980 |

The two common workloads (a repeated one-row-size footprint and single 1×1 items) are **identical**, not
just close: a one-row child of a narrow grid never looks at the set, and the wide path's start for a
repeated wide row is the same row the old exact hint gave.

Independent first fit, odd and short scratch (run and green, unchanged tests):
`packer_matches_independent_two_dimensional_first_fit` (1–16 columns, five shape families, 100 cases
each; also pins that a failed place leaves `taken`, `from`, `blocked` and the set untouched),
`shared_floor_matches_first_fit_with_changing_short_scratch` (1–16 columns, random short slices, wide
odd byte counts never expose a partial row), `incomparable_floor_evictions_match_independent_oracle_with_short_scratch`
(4–16 columns, six incomparable footprints, failure atomicity), `odd_and_short_wide_scratch_do_not_get_partially_written`,
`the_rows_children_cover_between_them_are_always_enough`, and
`regression_dense_packer_matches_independent_first_fit_with_holes`.

In-tree diagnostics (they print with `--nocapture`, in the unit test module):
`profile_three_incomparable_footprints_and_backfill`, `profile_four_…`,
`profile_eight_incomparable_footprints_reach_the_kept_capacity` (8 × 1600 items: 39,064 visits in 8
columns and 32,947 in 9; the set is full and compacted at the end), and
`incomparable_footprints_need_one_retained_entry_each` (400 children, every fifth against a shorter
slice: production 3,003 / 1,907 visits against the 4-entry ideal 2,991 / 1,896 in five and nine columns).

## Tests run (all green)

```
CARGO_TARGET_DIR=/tmp/f12-target-packed-hints CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0 \
  CARGO_INCREMENTAL=0 cargo test -p tsubo --lib                 # 265 passed
… cargo test -p tsubo --lib dense -- --nocapture                # 28 passed (dense)
… cargo test -p tsubo --test wrap_oracle                        # 34 passed
… cargo test -p tsubo --test walk                               # 38 passed, 6 ignored
… cargo test -p tsubo --test taffy_oracle                       # 18 passed, 1 ignored
… cargo test -p fusuma-ui --features box-model,alloc dense --lib # 6 passed
… cargo check -p tsubo --target thumbv6m-none-eabi              # ok
… cargo doc -p tsubo --no-deps                                  # ok
cargo fmt --all -- --check                                      # clean
… cargo clippy -p tsubo --all-targets -- -D warnings            # clean
```

New/rewritten unit tests in `dense`:

- `a_retained_place_bounds_only_footprints_that_contain_it` — both dimensions (a narrower or a shorter
  query gets no bound).
- `an_unrepresentable_place_is_not_retained` — span/rows/row outside the fields are dropped, the whole
  field range round-trips, a representable place still lands.
- `a_one_row_child_of_a_narrow_grid_never_looks_at_the_kept_places` — with a synthetic place that would
  move the child, the 1×1 placement stays the first fit and `hints` is untouched.
- `a_ninth_footprint_evicts_only_the_oldest_hint` — nine incomparable places, oldest evicted, survivors
  keep their bound, a one-row hole is still backfilled (the old `a_third_footprint_evicts_only_a_hint`).
- `assert_frontier` helper (no hole, no duplicate) used after every placement in the exhaustive test.
- `regression_dense_footprint_hint_matches_independent_first_fit` (was
  `…_both_dimensions_after_eviction`): every six-step word over four footprints in 3 and 9 columns was
  already checked against first fit; the `previous`/`older`/`floor` bookkeeping flags are gone and each
  step now also asserts `start <= placed row` and the frontier invariant.
- `profile_eight_incomparable_footprints_reach_the_kept_capacity` — a capacity diagnostic on the
  production packer (prints visits).

## Mutants (manual, one file at a time, restored from a copy and `touch`ed)

| mutant | caught by |
|---|---|
| `start_narrow` loses the `rows > 1` guard | `a_one_row_child_of_a_narrow_grid_never_looks_at_the_kept_places` |
| `bound` span test `<=` → `<` | 5 tests (incl. `a_retained_place_bounds_only_footprints_that_contain_it`) |
| `bound` rows test `<=` → `<` | 5 tests |
| `Hint::pack` returns the packed word instead of `None` (truncates) | `an_unrepresentable_place_is_not_retained` |
| `remember` drops `hints[kept..].fill(EMPTY)` (stale copy) | `regression_dense_footprint_hint_matches_independent_first_fit` |
| `start_wide` ignores the set | `alternating_two_footprints_keep_both_search_hints`, `three_containing_footprints_do_not_rescan_old_holes` |
| `blocked` starts at the bound row (unsound prefix) | 11 tests, incl. every independent-first-fit oracle |

7 of 7 caught; each was compiled and run (a mutant that does not compile kills nothing).

## Not done / residual risk

- **No timings.** One-minute load was 2.2–4.1 (other agents on the box): not quiet, so there is no
  speed claim and no small-item or alternating-shape ABBA run. The visit counts above are deterministic
  search work, not latency.
- Docs: `docs/plans/engine-residency/README.md` ("Such a swap is not applied here …") and the
  `docs/ROADMAP.md` line (open item 1, "one entry per footprint in play is the bound") are now out of
  date. They are outside this worktree's allowed scope (dense module + this receipt only); the landing
  commit should carry the paragraph.
- `Packer` bytes are measured; embedded **stack growth** beyond the 4-byte shrink and the row-probe
  counts are not measured separately. No recursion was added.
- Rows > `2^19-1` keep no hint (grids above 524,287 rows scan as before). Rows > 255 are never retained.
- The `Hint` set is consulted on the wide path for one-row children: visits are unchanged there, but the
  extra set scan is per-placement work that no timestamp here proves neutral.

## Appendix: visits harness

```rust
// Row-visit receipt for the packed dense hints: the same workloads against the packer at
// 2cedf343 (three retained tuples) and the packed set, with the answers checksummed.
#[cfg(not(new))]
#[path = "dense-base-visits.rs"]
mod dense;
#[cfg(new)]
#[path = "dense-new-visits.rs"]
mod dense;

fn run(mode: &str, cols: u8) -> (u64, u64) {
    let items = 6400usize;
    let mut taken = vec![0u8; items * 12 + 16];
    let mut p = dense::Packer::new(cols, &mut taken);
    p.place(&mut taken, u32::from(cols).saturating_sub(1).max(1), 1).unwrap();
    p.place(&mut taken, u32::from(cols), 1).unwrap();
    p.place(&mut taken, 1, 6).unwrap();
    let mut checksum = 0u64;
    for i in 0..items {
        let (span, rows) = match mode {
            "small" => (1, 1),
            "repeated" => (1, 3),
            "contained" => (1, 2 + (i % 3) as u32),
            "three" => [(3, 2), (2, 3), (1, 4)][i % 3],
            "four" => [(4, 2), (3, 3), (2, 4), (1, 5)][i % 4],
            "eight" => { let k = (i % 8) as u32; (k + 1, 9 - k) }
            _ => unreachable!(),
        };
        let (row, col) = p.place(&mut taken, span, rows).unwrap();
        checksum = checksum.wrapping_mul(1_000_003).wrapping_add((u64::from(row) << 8) | u64::from(col));
    }
    (p.visited as u64, checksum)
}

fn main() {
    println!("packer size = {}", core::mem::size_of::<dense::Packer>());
    for mode in ["small", "repeated", "contained", "three", "four", "eight"] {
        for cols in [4u8, 5, 8, 9, 12, 16] {
            let (visits, checksum) = run(mode, cols);
            println!("{mode} {cols} visits={visits} checksum={checksum:016x}");
        }
    }
}
```

Each module copy was prepared with (base = `git show 2cedf343:crates/tsubo/src/dense.rs`):

```
python3 - <<'PY'
p = "dense-<rev>-visits.rs"
s = open(p).read()
for a, b in [("    #[cfg(test)]\n    visited: usize,", "    pub visited: usize,"),
             ("            #[cfg(test)]\n            visited: 0,", "            visited: 0,"),
             ("            #[cfg(test)]\n            {\n                self.visited += 1;\n            }",
              "            self.visited += 1;")]:
    assert s.count(a) >= 1
    s = s.replace(a, b)
open(p, "w").write(s)
PY
rustc --edition 2024 -O --cfg oldvisits visits.rs -o visits-old
rustc --edition 2024 -O --cfg new       visits.rs -o visits-new
./visits-old > old.txt; ./visits-new > new.txt
```

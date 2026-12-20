# LAY-05 / A11b historical timeout inventory

Prepared from the retained A11 final logs. T01–T08 yielded **7 caught, 1 still timeout**; T09–T14 and T15–T20 each yielded **6 caught**, although a separate T09 integration test still timed out under its mutant. T21–T24 were independently rerun and **all four still timeout** on two inputs. T25–T32 yielded **7 caught and 1 still timeout**. Of 43 historical mutants, **26 are caught, 6 remain timeout, and 11 toolkit mutants were not rerun**; thus 17 mutant records remain unresolved, plus the separately reported T09 integration-test timeout. Historical source coordinates can have moved or the code can have changed; re-identify each mutation against the current tree before running it in isolation. Do not count timeout as caught or equivalent.

The tsubo final run covered `tree.rs` and `wrap.rs` with all tsubo tests (22s auto test timeout). The toolkit final run covered `layout.rs` with `box-model,alloc,check-layout`, `--lib --test walks_agree`, `ORACLE_CASES=3000` (20s auto test timeout). See A11 in `AUDIT.md`. These records are associated with the A11 work in `b41e11f` and `41c5f8b`; they are not current-tree line numbers.

Retained sources: `/tmp/sumie/a11-mut-final.log` SHA-256 `388acfd4f366725ac90e18e8433b4f803af4566b2947f486b22d9fdd7b7381ec`; `/tmp/sumie/a11-mut-ui-final.log` SHA-256 `36a0a7f396b6fedb7197bc73ee5ddbbff6bd16e6733018fd7b3fe7b780918fde`. Source logs are machine-local; verbatim timeout records follow so the inventory survives their removal.

## Tsubo: historical 32 timeout records (19 now caught; 13 unresolved)

```text

TIMEOUT  crates/tsubo/src/tree.rs:478:47: replace || with && in Kids<'_, T>::fill in 1s build + 22s test
TIMEOUT  crates/tsubo/src/tree.rs:478:41: replace <= with > in Kids<'_, T>::fill in 1s build + 22s test
TIMEOUT  crates/tsubo/src/tree.rs:483:21: replace > with < in Kids<'_, T>::fill in 1s build + 22s test
TIMEOUT  crates/tsubo/src/tree.rs:483:35: replace - with + in Kids<'_, T>::fill in 1s build + 22s test
TIMEOUT  crates/tsubo/src/tree.rs:483:35: replace - with / in Kids<'_, T>::fill in 1s build + 22s test
TIMEOUT  crates/tsubo/src/tree.rs:483:70: replace < with == in Kids<'_, T>::fill in 1s build + 22s test
TIMEOUT  crates/tsubo/src/tree.rs:485:19: replace -= with /= in Kids<'_, T>::fill in 1s build + 22s test
TIMEOUT  crates/tsubo/src/tree.rs:491:14: replace > with >= in Kids<'_, T>::fill in 1s build + 22s test
TIMEOUT  crates/tsubo/src/tree.rs:558:9: replace <impl Cells for Kids<'_, T>>::placed -> Option<(u32, u32)> with None in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:251:5: replace free_run -> Option<u32> with None in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:252:73: replace || with && in free_run in 2s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:252:94: replace == with != in free_run in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:252:80: replace & with | in free_run in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:252:80: replace & with ^ in free_run in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:300:9: replace Spans<Id>::pending -> bool with true in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:302:29: replace > with == in Spans<Id>::pending in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:302:29: replace > with >= in Spans<Id>::pending in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:307:9: replace Spans<Id>::begin_row with () in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:310:23: replace == with != in Spans<Id>::begin_row in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:321:20: replace -= with /= in Spans<Id>::begin_row in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:517:18: replace < with <= in FlowGrow::solve in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:518:27: replace + with * in FlowGrow::solve in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:522:26: replace - with + in FlowGrow::solve in 0s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:522:26: replace - with / in FlowGrow::solve in 0s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:888:9: replace Wrap::line -> bool with true in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:893:32: delete ! in Wrap::line in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:906:21: replace > with == in Wrap::line in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:906:21: replace > with < in Wrap::line in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:949:34: replace && with || in Wrap::line in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:949:30: replace > with >= in Wrap::line in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:959:23: replace += with *= in Wrap::line in 1s build + 22s test
TIMEOUT  crates/tsubo/src/wrap.rs:991:22: replace > with < in Wrap::line in 1s build + 22s test
```

## Toolkit: historical 11 timeout records (all unresolved, not rerun)

```text

TIMEOUT  crates/fusuma-ui/src/layout.rs:57:9: replace <impl Cells for Kids<'_, N>>::first -> Option<u16> with Some(0) in 4s build + 20s test
TIMEOUT  crates/fusuma-ui/src/layout.rs:57:9: replace <impl Cells for Kids<'_, N>>::first -> Option<u16> with Some(1) in 4s build + 20s test
TIMEOUT  crates/fusuma-ui/src/layout.rs:62:9: replace <impl Cells for Kids<'_, N>>::after -> Option<u16> with Some(0) in 4s build + 20s test
TIMEOUT  crates/fusuma-ui/src/layout.rs:62:9: replace <impl Cells for Kids<'_, N>>::after -> Option<u16> with Some(1) in 5s build + 20s test
TIMEOUT  crates/fusuma-ui/src/layout.rs:116:9: replace <impl Cells for Kids<'_, N>>::placed -> Option<(u32, u32)> with None in 4s build + 20s test
TIMEOUT  crates/fusuma-ui/src/layout.rs:402:9: replace Tree<N>::first_changed_leaf -> usize with 1 in 4s build + 20s test
TIMEOUT  crates/fusuma-ui/src/layout.rs:410:9: replace Tree<N>::first_changed_child -> Option<usize> with Some(0) in 5s build + 20s test
TIMEOUT  crates/fusuma-ui/src/layout.rs:410:9: replace Tree<N>::first_changed_child -> Option<usize> with Some(1) in 5s build + 20s test
TIMEOUT  crates/fusuma-ui/src/layout.rs:422:9: replace Tree<N>::post_next_changed -> Option<usize> with Some(1) in 4s build + 20s test
TIMEOUT  crates/fusuma-ui/src/layout.rs:816:9: replace Tree<N>::live -> Option<u16> with Some(0) in 4s build + 20s test
TIMEOUT  crates/fusuma-ui/src/layout.rs:816:9: replace Tree<N>::live -> Option<u16> with Some(1) in 4s build + 20s test
```

## LAY-05 isolated rerun: `Kids::fill` (T01–T08)

Compared `git show 41c5f8b:crates/tsubo/src/tree.rs` with the current source: the complete `Kids::fill` function body is byte-identical (SHA-256 `4440e858bcbbb7470ede62042738e6016cd5c3123c8ab3709298a9ce30a1f5d5` for each). The surrounding traversal changed later: the body now handles the scratchless, out-of-order **batched** path; source-order and indexed paths can bypass it. These eight historical mutations are still applicable, not superseded. The pre-existing reverse-order batch regression was extracted to a helper without changing its eleven sizes or assertions; three separate tests select exactly 2, 17 or 32 children, avoiding the historical full-suite/long-loop confound. The original regression passed before and after the extraction.

Each cell below is an **independent mutant build and one exact-filter test process**, not a pass of the whole suite. `survived` means only that particular test finished successfully, not that the mutation is equivalent. `caught` means the selected test failed on the mutant; the unmutated test passed. `timeout` means the selected process exceeded 5 seconds and is not counted as caught. All builds were viable. The original and current locations identify the same operation; the current coordinates below refer to the unmutated source at the time of this rerun.

| ID | Historical → current tree.rs location | Mutation | n=2 | n=17 | n=32 | Classification |
|---|---|---|---|---|---|---|
| T01 | 478:47 → 545:47 | `||` → `&&` | survived | caught | caught | caught |
| T02 | 478:41 → 545:41 | `<=` → `>` | survived | caught | caught | caught |
| T03 | 483:21 → 550:21 | `>` → `<` | caught | caught | caught | caught |
| T04 | 483:35 → 550:35 | `-` → `+` | caught | caught | caught | caught |
| T05 | 483:35 → 550:35 | `-` → `/` | caught | caught | caught | caught |
| T06 | 483:70 → 550:70 | `<` → `==` | caught | caught | caught | caught |
| T07 | 485:19 → 552:19 | `-=` → `/=` | timeout | timeout | timeout | **timeout, unresolved** |
| T08 | 491:14 → 558:14 | `>` → `>=` | survived | survived | caught | caught |

For T07, the two-child reverse fixture reaches `i = 1`, with `at < k`, so mutant `i /= 1` leaves `i` at 1 on every iteration; this explains the observed timeouts, but they remain classified as timeouts, not kills. At the time of this T01–T08 slice, no mutants in the remaining 24 tsubo records or 11 toolkit records were run; subsequent reruns are recorded below. No tolerance changed. Verification passed: `just layout-gate` (Node 224 bytes), `nu scripts/ci/quality_gate.nu`, `nu scripts/design.nu check`, and `walks_agree` with `ORACLE_CASES=40000` for seeds 7, 1, 99, 1234 and 31337 in both `box-model` and `box-model,alloc`. The exact T01/n=17 reproduction command below was also rerun and caught the single selected mutant.

### Reproduce an isolated cell

On the retained tree, with `cargo-mutants 27.1.0`, rustc 1.100.0 and the test names above, warm all targets first: `CARGO_TARGET_DIR=/tmp/sumie/tsubo CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 cargo test -p tsubo --no-run`; run each unmutated test separately, e.g. `cargo test -p tsubo --lib -- --exact tree::dirty_tests::lay05_reverse_17`. Set the same environment variables for the commands below. This example reproduces T01 / n=17; change `L`, `C`, `R` and `N` for each table row. **Run serially in an owned worktree:** `--in-place` temporarily mutates the source and restores it on normal completion.

```sh
L=545 C=47 R='replace [|][|] with &&' N=17
python3 - "$L" <<'PYDIFF'
import pathlib, sys
line = int(sys.argv[1]); path = 'crates/tsubo/src/tree.rs'
text = pathlib.Path(path).read_text().splitlines()[line - 1]
pathlib.Path('/tmp/lay05-one-line.diff').write_text(
    f'diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n'
    f'@@ -{line},1 +{line},1 @@\n-{text}\n+{text}\n')
PYDIFF
mkdir -p /tmp/lay05-one
cargo mutants --no-config -p tsubo -f crates/tsubo/src/tree.rs \
  --in-diff /tmp/lay05-one-line.diff -F "^crates/tsubo/src/tree[.]rs:$L:$C: $R in Kids" --list
cargo mutants --no-config --in-place --baseline skip -p tsubo -f crates/tsubo/src/tree.rs \
  --in-diff /tmp/lay05-one-line.diff -F "^crates/tsubo/src/tree[.]rs:$L:$C: $R in Kids" \
  --timeout 5 --build-timeout 60 --output /tmp/lay05-one \
  -- --lib "tree::dirty_tests::lay05_reverse_$N" -- --exact
```

Require `--list` to print exactly one mutation before running, and inspect `mutants.out/outcomes.json` and its test log to confirm `running 1 test`; the process returns nonzero for survivors/timeouts. The one-line diff is a selection restriction: this cargo-mutants version otherwise also lists an unrelated struct-field mutation despite a location regex. The remaining row regexes are T02 `replace <= with >`, T03 `replace > with <`, T04 `replace - with [+]`, T05 `replace - with /`, T06 `replace < with ==`, T07 `replace -= with /=`, and T08 `replace > with >=`. Raw machine-local logs and JSON are under `/tmp/sumie/lay05-isolated/T<ID>-n<N>/mutants.out/`; they are not needed to regenerate the results.

## LAY-05 isolated rerun: `Kids::placed` and `free_run` (T09–T14)

The singleton immediately following T01–T08 and the following five `free_run` mutations were selected; T07 was **not rerun** and remains an unresolved timeout. Compared each function body against `git show 41c5f8b` at the historical source: `Kids::placed` is byte-identical (SHA-256 `2f342fe3323748337e8f201f81efedb6117bc27172aeeba164051b7084fd0aab`); `free_run` is byte-identical (SHA-256 `607e0a6e75072a3d025ca80aace99e32a6c33295f97a8c569a5ea0a7e9e2de00`). The full surrounding implementations changed, so these hashes establish the selected bodies only, not equivalence of the old and new walks.

The short-batch regression now additionally asserts that `Kids::placed(1)` returns its stored `(0, 1)`. Three separate tests check `free_run` for one clear tracked column (`clear`), skipping an occupied tracked column (`skip`), and the first untracked column 16 (`beyond`), respectively. Each test has one input and each table cell is a separate mutant build and exact-filter test process, with a warm unmutated build and independently passing unmutated test. `survived` means only that the specified test passed; it is not an equivalence classification. `timeout` remains a timeout, not a catch. All six mutant builds were viable.

| ID | Historical → current location | Mutation | short / clear | layout / skip | beyond | Mutant classification |
|---|---|---|---|---|---|---|
| T09 | tree.rs 558:9 → 669:9 | `Kids::placed` → `None` | caught | **timeout** | — | caught by short test; layout timeout remains observed |
| T10 | wrap.rs 251:5 → 332:5 | `free_run` → `None` | caught | caught | caught | caught |
| T11 | wrap.rs 252:73 → 333:73 | `||` → `&&` | caught | caught | caught | caught |
| T12 | wrap.rs 252:94 → 333:94 | `==` → `!=` | caught | caught | survived | caught |
| T13 | wrap.rs 252:80 → 333:80 | `&` → `\|` | caught | caught | survived | caught |
| T14 | wrap.rs 252:80 → 333:80 | `&` → `^` | caught | caught | survived | caught |

For T09, `short` is `tree::dirty_tests::regression_dense_walk_finishes_a_short_batch_without_rescanning` (`--lib`) and `layout` is `regression_dense_index_matches_fallback_and_rebuilds_after_changes` (`--test=walk`). The direct test failed specifically at the stored-cell assertion, so the mutant is caught independently of the integration test. The integration test exceeded the 5-second timeout under the mutant; the unmutated test finished, but the reason for the mutant timeout was not investigated and is not counted as a catch. For T10–T14, `clear`, `skip` and `beyond` are respectively the exact `--lib` names `wrap::tests::lay05_free_run_clear_one`, `wrap::tests::lay05_free_run_skips_occupied` and `wrap::tests::lay05_free_run_untracked_column`. The beyond-column survivors do not imply equivalence: the original short-circuits the occupancy expression there. Overall: 17 isolated runs, 13 caught test results, 3 per-test survivors, 1 integration-test timeout; six mutant IDs are caught.

### Reproduce a T09–T14 cell

Use the warm-build environment and serial `--in-place` precautions above. In the following template, set `(FILE,L,C,R)` using the table and these exact regex values: T09 `tree,669,9,'replace <impl Cells for Kids.*placed.* with None'`; T10 `wrap,332,5,'replace free_run.* with None'`; T11 `wrap,333,73,'replace [|][|] with &&'`; T12 `wrap,333,94,'replace == with !='`; T13 `wrap,333,80,'replace & with [|]'`; T14 `wrap,333,80,'replace & with \^'`. The example is T14 / clear. Set `TARGET=--lib` and `TEST` to any of the three exact wrap tests above, or for T09 use `TARGET=--lib` and its short test, or `TARGET=--test=walk` and its layout test. **The integration timeout is expected under T09 and is not a pass.**

```sh
FILE=wrap L=333 C=80 R='replace & with \^'
TARGET=--lib TEST=wrap::tests::lay05_free_run_clear_one
python3 - "$FILE" "$L" <<'PYDIFF'
import pathlib, sys
name, number = sys.argv[1], int(sys.argv[2])
path = f'crates/tsubo/src/{name}.rs'
text = pathlib.Path(path).read_text().splitlines()[number - 1]
pathlib.Path('/tmp/lay05-next-line.diff').write_text(
    f'diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n'
    f'@@ -{number},1 +{number},1 @@\n-{text}\n+{text}\n')
PYDIFF
mkdir -p /tmp/lay05-next-one
cargo mutants --no-config -p tsubo -f "crates/tsubo/src/$FILE.rs" \
  --in-diff /tmp/lay05-next-line.diff -F "^crates/tsubo/src/$FILE[.]rs:$L:$C: $R" --list
cargo mutants --no-config --in-place --baseline skip -p tsubo -f "crates/tsubo/src/$FILE.rs" \
  --in-diff /tmp/lay05-next-line.diff -F "^crates/tsubo/src/$FILE[.]rs:$L:$C: $R" \
  --timeout 5 --build-timeout 60 --output /tmp/lay05-next-one \
  -- "$TARGET" "$TEST" -- --exact
```

As above, require exactly one listed mutation and verify `running 1 test` in the output log. The 17 raw machine-local logs and JSON are in `/tmp/sumie/lay05-next-isolated/T<ID>-<case>/mutants.out/`. No tolerance or production behavior changed. The T14/clear example above was rerun and caught exactly one mutation. Verification passed: `just layout-gate` (Node 224 bytes), `nu scripts/ci/quality_gate.nu`, `nu scripts/design.nu check`, and `walks_agree` with `ORACLE_CASES=40000` for seeds 7, 1, 99, 1234 and 31337 in both `box-model` and `box-model,alloc`. At the end of T09–T14, the next unrun cluster was `Spans::pending` / `Spans::begin_row`; its subsequent rerun is recorded below. T07 remains open independently.

## LAY-05 isolated rerun: `Spans::pending` / `Spans::begin_row` (T15–T20)

Compared both function bodies against `git show 41c5f8b:crates/tsubo/src/wrap.rs`: each is byte-identical to current source. SHA-256 of `pending` is `3729c3f1979ecb712ef36838ce27df737c0ac0776d53a408415cf331340501d4`; `begin_row` is `3bbac1291b03b960efd987c06e82c3dcc22a40cbab2399bf9d19b77d8b830fef`. This compares those bodies, not the surrounding walk. No production code or tolerance changed. T07 and the separately observed T09 integration timeout were not rerun.

Six single-scenario unit tests exercise pending state when empty, active or exhausted, and row-start state for an active span, a gap before a span, or a final span. Each cell below is an independent mutant build and **one exact-filter test process**. Each unmutated test passed individually before and after the runs; all mutant builds were viable. `survived` means the named test passed on that mutant, not that it is equivalent. `caught` means the named test failed; each of the six IDs has at least one caught result.

| ID | Historical → current wrap.rs location | Mutation | empty / active | active / gap | exhausted / last | Classification |
|---|---|---|---|---|---|---|
| T15 | 300:9 → 381:9 | `pending` → `true` | caught | survived | caught | caught |
| T16 | 302:29 → 383:29 | `>` → `==` | survived | survived | caught | caught |
| T17 | 302:29 → 383:29 | `>` → `>=` | survived | survived | caught | caught |
| T18 | 307:9 → 388:9 | `begin_row` → `()` | caught | caught | caught | caught |
| T19 | 310:23 → 391:23 | `==` → `!=` | caught | caught | caught | caught |
| T20 | 321:20 → 402:20 | `-=` → `/=` | caught | caught | caught | caught |

For T15–T17, columns are tests `wrap::tests::lay05_spans_pending_empty`, `_pending_active`, `_pending_exhausted`. For T18–T20, columns are `wrap::tests::lay05_spans_begin_active`, `_begin_gap`, `_begin_last`. The active pending fixture has an unused earlier column: T16 can survive that one test because its erroneous zero comparison sees the gap. This is why the exhausted case is independently necessary; the survivor is not labeled equivalent. Total: 18 isolated runs, **13 caught test results and 5 per-test survivors**, no timeouts or unviable builds; all six mutant IDs are caught.

### Reproduce a T15–T20 cell

Use an owned, warm build target, `CARGO_BUILD_JOBS=2`, `CARGO_INCREMENTAL=0`, `CARGO_PROFILE_DEV_DEBUG=0` and `CARGO_TARGET_DIR=/tmp/sumie/tsubo`. Warm with `cargo test -p tsubo --no-run`, then run each unmutated test separately, for example `cargo test -p tsubo --lib -- --exact wrap::tests::lay05_spans_pending_exhausted`. The following example is T17 / exhausted. For the other IDs, set `(L,C,R)` to T15 `(381,9,'replace Spans<Id>::pending -> bool with true')`; T16 `(383,29,'replace > with == in Spans<Id>::pending')`; T17 `(383,29,'replace > with >= in Spans<Id>::pending')`; T18 `(388,9,'replace Spans<Id>::begin_row with [(][)]')`; T19 `(391,23,'replace == with != in Spans<Id>::begin_row')`; T20 `(402,20,'replace -= with /= in Spans<Id>::begin_row')`; and choose the matching exact test name from the table. `--in-place` temporarily edits the owned worktree and must be run serially.

```sh
L=383 C=29 R='replace > with >= in Spans<Id>::pending'
TEST=wrap::tests::lay05_spans_pending_exhausted
python3 - "$L" <<'PYDIFF'
import pathlib, sys
line = int(sys.argv[1]); path = 'crates/tsubo/src/wrap.rs'
text = pathlib.Path(path).read_text().splitlines()[line - 1]
pathlib.Path('/tmp/lay05-spans-line.diff').write_text(
    f'diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n'
    f'@@ -{line},1 +{line},1 @@\n-{text}\n+{text}\n')
PYDIFF
mkdir -p /tmp/lay05-spans-one
cargo mutants --no-config -p tsubo -f crates/tsubo/src/wrap.rs \
  --in-diff /tmp/lay05-spans-line.diff -F "^crates/tsubo/src/wrap[.]rs:$L:$C: $R" --list
cargo mutants --no-config --in-place --baseline skip -p tsubo -f crates/tsubo/src/wrap.rs \
  --in-diff /tmp/lay05-spans-line.diff -F "^crates/tsubo/src/wrap[.]rs:$L:$C: $R" \
  --timeout 5 --build-timeout 60 --output /tmp/lay05-spans-one \
  -- --lib "$TEST" -- --exact
```

Require one listed mutation and `running 1 test` in the output log. The T17/exhausted example was rerun and caught exactly one mutation. Raw machine-local evidence is in `/tmp/sumie/lay05-spans-isolated/T<ID>-<case>/mutants.out/`. Verification passed: `just layout-gate` (Node 224 bytes), `nu scripts/ci/quality_gate.nu`, `nu scripts/design.nu check`, and `walks_agree` with `ORACLE_CASES=40000` for seeds 7, 1, 99, 1234 and 31337 in both `box-model` and `box-model,alloc`. At the end of T15–T20, the next unrun historical cluster was `FlowGrow::solve`; its later rerun is recorded below. T07 remains unresolved and the T09 integration timeout remains separately open.

## LAY-05 isolated rerun: `FlowGrow::solve` (T21–T24)

Compared the entire function body with `git show 41c5f8b:crates/tsubo/src/wrap.rs`: it is byte-identical (SHA-256 `aadd735d064159537e9c792a8e8e29e57e5c2ae9aa3a3f9d9c82afa535ed6b08` for both). This is body identity, not a claim that callers have not changed. The historical four mutations are applicable, not superseded. No production code or tolerance changed; T07 and the independent T09 integration timeout were not rerun.

Each cell is one mutation and one exact-filter test process, with a warm unmutated build. `overfull` checks the early rejection before the bisection; `exact` checks the returned level, room and weight at an exact fit; `shared` checks the fixed-point level, room and weight for two growing children. All three tests passed independently before and after the mutant runs, and the original combined regression also passed. All four mutant builds were viable. `survived` means the selected test passed on that mutant, not that it is equivalent; `timeout` means that one filtered process exceeded five seconds and is **not a catch**.

| ID | Historical → current wrap.rs location | Mutation | overfull | exact | shared | Classification |
|---|---|---|---|---|---|---|
| T21 | 517:18 → 598:18 | `while lo < hi` → `<=` | survived | timeout | timeout | **timeout, unresolved** |
| T22 | 518:27 → 599:27 | `lo + hi` → `lo * hi` | survived | timeout | timeout | **timeout, unresolved** |
| T23 | 522:26 → 603:26 | `mid - 1` → `mid + 1` | survived | timeout | timeout | **timeout, unresolved** |
| T24 | 522:26 → 603:26 | `mid - 1` → `mid / 1` | survived | timeout | timeout | **timeout, unresolved** |

The 12 isolated runs produced four per-test survivors, eight timeouts, zero catches and zero unviable builds. The overfull input returns before the mutated bisection and therefore cannot classify these mutations as equivalent. In the exact-fit scenario `used(0) == total`: T21 can keep looping after `lo == hi == 0`, T22 can keep choosing zero while `lo == 0`, T23 can keep `hi == 2` at `mid == 1`, and T24 can keep `hi == 1` at `mid == 1`. These explain the observed non-progress but do not convert the observed timeouts to catches. The shared-room test also timed out independently for every ID.

### Reproduce a T21–T24 cell

On an owned worktree and warmed target, set `CARGO_TARGET_DIR=/tmp/sumie/tsubo CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0` (and use `CARGO_NET_OFFLINE=true` when dependencies are already cached). Warm with `cargo test -p tsubo --no-run`, then run each unmutated test separately, e.g. `cargo test -p tsubo --lib -- --exact wrap::tests::lay05_growth_exact_fit`. Test names are `wrap::tests::lay05_growth_overfull`, `wrap::tests::lay05_growth_exact_fit`, and `wrap::tests::lay05_growth_shared_room`. Set `(L,C,R)` to T21 `(598,18,'replace < with <= in FlowGrow::solve')`; T22 `(599,27,'replace [+] with [*] in FlowGrow::solve')`; T23 `(603,26,'replace - with [+] in FlowGrow::solve')`; T24 `(603,26,'replace - with / in FlowGrow::solve')`. This example is the **surviving** T21/overfull cell. Choose `TEST=wrap::tests::lay05_growth_exact_fit` or `_shared_room` to reproduce a timeout. `--in-place` temporarily edits the owned worktree and must be run serially.

```sh
L=598 C=18 R='replace < with <= in FlowGrow::solve'
TEST=wrap::tests::lay05_growth_overfull
python3 - "$L" <<'PYDIFF'
import pathlib, sys
line = int(sys.argv[1]); path = 'crates/tsubo/src/wrap.rs'
text = pathlib.Path(path).read_text().splitlines()[line - 1]
pathlib.Path('/tmp/lay05-grow-line.diff').write_text(
    f'diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n'
    f'@@ -{line},1 +{line},1 @@\n-{text}\n+{text}\n')
PYDIFF
mkdir -p /tmp/lay05-grow-one
cargo mutants --no-config -p tsubo -f crates/tsubo/src/wrap.rs \
  --in-diff /tmp/lay05-grow-line.diff -F "^crates/tsubo/src/wrap[.]rs:$L:$C: $R" --list
cargo mutants --no-config --in-place --baseline skip -p tsubo -f crates/tsubo/src/wrap.rs \
  --in-diff /tmp/lay05-grow-line.diff -F "^crates/tsubo/src/wrap[.]rs:$L:$C: $R" \
  --timeout 5 --build-timeout 60 --output /tmp/lay05-grow-one \
  -- --lib "$TEST" -- --exact
```

Require one listed mutation and `running 1 test` in the output log. The overfull cell is expected to survive and `cargo mutants` returns nonzero; the timeouts are also nonzero. The T21/overfull example was rerun and reproduced one survivor (exit 2). Raw machine-local evidence is in `/tmp/sumie/lay05-grow-isolated/T<ID>-<case>/mutants.out/`. Verification passed: `just layout-gate` (Node 224 bytes), `nu scripts/ci/quality_gate.nu`, `nu scripts/design.nu check`, and `walks_agree` with `ORACLE_CASES=40000` for seeds 7, 1, 99, 1234 and 31337 in both `box-model` and `box-model,alloc`. At the end of T21–T24, the next unrun cluster was `Wrap::line` (eight records at old wrap.rs 888–991); its later rerun is recorded below. T07 and T21–T24 remain unresolved, and the T09 integration timeout remains separately open.

## LAY-05 isolated rerun: `Wrap::line` (T25–T32)

Compared the entire function body with `git show 41c5f8b:crates/tsubo/src/wrap.rs`: it is byte-identical (SHA-256 `207724fd761ded557dfe9e3bc67d4efa00b1b2e1207eab848b1cf309cced9e45` for both). This is body identity, not a claim that callers have not changed. All eight historical mutations are applicable, not superseded. No production code or tolerance changed; T07, T21–T24 and the independent T09 integration timeout were not rerun.

New direct state tests cover an empty flow, two fitting children, an oversized first child, pending grid-span state without children, and pending grid-span state with a child. The existing `a_flow_does_not_consume_grid_span_state` test independently checks that a flow does not consume grid span state. Each ran unmutated with an exact filter before and after the mutant runs. Each cell below is one isolated mutant build and one exact-filter test process; each selected exactly one mutant and `running 1 test`. All mutant builds were viable. `survived` means the specified test passed on that mutant, not that it is equivalent; `timeout` means that filtered process exceeded five seconds and is **not a catch**.

| ID | Historical → current wrap.rs location | Mutation | Exact test (`wrap::tests::` prefix) | Result | Classification |
|---|---|---|---|---|---|
| T25 | 888:9 → 969:9 | return `true` | `lay05_line_empty` | caught | caught |
| T26 | 893:32 → 974:32 | delete `!` | `lay05_line_pending_without_children` | caught | caught |
| T27 | 906:21 → 987:21 | `>` → `==` | `a_flow_does_not_consume_grid_span_state` | caught | caught |
| T28 | 906:21 → 987:21 | `>` → `<` | `lay05_line_grid_pending_with_child` | caught | caught |
| T29 | 949:34 → 1030:34 | `&&` → `||` | `lay05_line_pair` | caught | caught |
| T30 | 949:30 → 1030:30 | `>` → `>=` | `lay05_line_pair`; `lay05_line_oversize` | survived; timeout | **timeout, unresolved** |
| T31 | 959:23 → 1040:23 | `+=` → `*=` | `lay05_line_pair` | caught | caught |
| T32 | 991:22 → 1072:22 | `>` → `<` | `lay05_line_pair` | caught | caught |

Nine isolated runs produced seven catches, one per-test survivor, one timeout and zero unviable builds. T30's fitting pair never reaches the changed boundary: the mutated extra check at `count == 0` is false when its first child fits. With an oversized first child, `count >= 0` admits the early break before any child is consumed; `cur.after` continues to point to that same child on successive iterations. This explains the observed non-progress but does not turn the timeout into a catch. All Tsubo historical records have now been individually rerun; the 11 toolkit records above remain unrun. T07, T21–T24 and T30 remain unresolved, as does the separate T09 integration timeout.

### Reproduce a T25–T32 cell

On an owned worktree and warmed target, set `CARGO_TARGET_DIR=/tmp/sumie/tsubo CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0` (and `CARGO_NET_OFFLINE=true` when dependencies are already cached). Warm only the selected test with `cargo test -p tsubo --lib -- --exact wrap::tests::lay05_line_pair`; the other exact names are in the table. Set `(L,C,R)` to T25 `(969,9,'replace Wrap::line -> bool with true')`; T26 `(974,32,'delete ! in Wrap::line')`; T27 `(987,21,'replace > with == in Wrap::line')`; T28 `(987,21,'replace > with < in Wrap::line')`; T29 `(1030,34,'replace && with [|][|] in Wrap::line')`; T30 `(1030,30,'replace > with >= in Wrap::line')`; T31 `(1040,23,'replace [+]= with [*]= in Wrap::line')`; T32 `(1072,22,'replace > with < in Wrap::line')`. This example is the **surviving** T30/pair cell; set `TEST=wrap::tests::lay05_line_oversize` for the T30 timeout. `--in-place` temporarily edits the owned worktree and must be run serially.

```sh
L=1030 C=30 R='replace > with >= in Wrap::line'
TEST=wrap::tests::lay05_line_pair
python3 - "$L" <<'PYDIFF'
import pathlib, sys
line = int(sys.argv[1]); path = 'crates/tsubo/src/wrap.rs'
text = pathlib.Path(path).read_text().splitlines()[line - 1]
pathlib.Path('/tmp/lay05-line.diff').write_text(
    f'diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n'
    f'@@ -{line},1 +{line},1 @@\n-{text}\n+{text}\n')
PYDIFF
mkdir -p /tmp/lay05-line-one
cargo mutants --no-config -p tsubo -f crates/tsubo/src/wrap.rs \
  --in-diff /tmp/lay05-line.diff -F "^crates/tsubo/src/wrap[.]rs:$L:$C: $R" --list
cargo mutants --no-config --in-place --baseline skip -p tsubo -f crates/tsubo/src/wrap.rs \
  --in-diff /tmp/lay05-line.diff -F "^crates/tsubo/src/wrap[.]rs:$L:$C: $R" \
  --timeout 5 --build-timeout 60 --output /tmp/lay05-line-one \
  -- --lib "$TEST" -- --exact
```

Require one listed mutation and `running 1 test` in the output log. The pair cell is expected to survive and `cargo mutants` returns nonzero; the timeout is also nonzero. Raw machine-local evidence is in `/tmp/sumie/lay05-line-isolated/T<ID>-<test>/mutants.out/`.

**Verification protocol:** on the rebased exact tree, run `nu scripts/ci/quality_gate.nu`, `nu scripts/design.nu check`, and `walks_agree` with `ORACLE_CASES=40000` for seeds 7, 1, 99, 1234 and 31337 in both `box-model` and `box-model,alloc`, then `just layout-gate` last. Full gates were deferred while another workspace's full gate was active. Reuse the owned target and disk guard; use a normal push only after the required gates pass.

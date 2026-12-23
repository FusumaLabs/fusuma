# Tsubo mutation pilot

The new workflow is a **pilot**, not evidence that mutation tests have run or that
Tsubo or the workspace has comprehensive mutation coverage. The workflow and
its controls need their first GitHub-hosted run before they can qualify a commit.
It never runs on public pull requests or organization/self-hosted runners.

- Tuesday's scheduled run tests a deterministic **1/20 shard** of mutations in
  `crates/tsubo/src/anchor.rs`. The selected mutations can change when source or
  tool versions change; preserve `selection.json`, not just the shard name.
- Manual `workflow_dispatch` requires `expected_sha` matching the dispatched
  ref's complete 40-character HEAD and a distinct full ancestor `base_sha`.
  It tests mutants on lines changed by `git diff --unified=0 base head` in
  `crates/tsubo/src/*.rs`. It does not infer a base from a branch name.
  Fetch-depth zero is needed for ancestry and diff. Zero or more than 50 selected
  mutants fails explicitly; select a smaller diff if necessary.
- Both modes use `cargo-mutants 27.1.0`, Rust 1.100.0 and Nushell 0.116.1,
  the locked workspace dependency graph and offline Cargo after fetch. A separate
  unmutated `cargo test -p tsubo --lib` baseline must pass; cargo-mutants also
  runs its own baseline. This tests **unit tests only**, not the integration,
  alloc/box-model variants, browser, GPU or mobile behavior.
- One mutation worker, two Cargo build jobs, per-test/build timeouts and a
  45-minute workflow timeout bound the job. A clean result requires every
  selected mutant caught. Survivors, timeouts, unviable mutants, incomplete runs,
  baseline failures and setup failures are not counted as passes; inspect the
  separate counts and logs, including those preserved after failure. Hosted job
  cancellation may prevent artifact upload and is not a result.
- Gitea explicitly reports **unavailable**; it must not imply a matching run.

After the workflow is on the default branch, dispatch it against an exact ref:

```text
gh workflow run mutation-tsubo.yml --ref <ref> -f expected_sha=<full-head> -f base_sha=<full-ancestor>
```

Download the corresponding `mutation-tsubo-<sha>-<attempt>` artifact. It keeps
provenance, changed diff (manual mode), selection, baseline output/status,
driver output/status and `mutants.out` including individual outcomes and logs.
The artifact is a CI receipt, not a substitute for checking the exact source and
workflow run. To reproduce locally use an isolated clean checkout with adequate
disk, the pinned tools and dependencies already installed, and a fresh output
path outside the checkout: `nu scripts/ci/mutation_tsubo.nu changed <head> <base> <out>`.
The pilot does not install tools and must not run in a dirty primary worktree.

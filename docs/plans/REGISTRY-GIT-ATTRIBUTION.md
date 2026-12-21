# Nushell registry Git attribution slice

This read-only slice extends `REGISTRY-NU-SLICE.md`; it is **not** a registry/package verifier, signature check, or release authorization. No Python or Cargo is involved. It requires a trusted Git executable and trusted, non-concurrently-mutated checkout, Git metadata, verifier files and receipt. The approval is an operator assertion, not an authenticated attestation.

`scripts/registry/git_attribution.nu` exports `verify-attribution` and `recheck-attribution`. The former calls the receipt/fresh-output preflight once, retains the exact validated receipt bytes, and then checks:

- the requested revision and version match the receipt; the canonical source is the Git checkout root and HEAD is that full 40-digit commit;
- Git reports no tracked/staged or non-ignored untracked changes, including in submodules; index entries with assume-unchanged or skip-worktree flags are refused;
- each accepted commit from the receipt is an ancestor of that revision, with replacement objects and grafts disabled;
- the approved version is `[workspace.package].version` in the **committed** `Cargo.toml`;
- the committed `scripts/project.nu` matches the verifier's own file, binding its `PUBLISH` list to the source under test; each listed crate's committed manifest has the expected package name and either the approved explicit version or `version.workspace = true`;
- the output is fresh and outside both registry and source, using the existing filesystem-identity/symlink/case-alias checks; the receipt and output are rechecked after Git operations.

`recheck-attribution` rechecks the original receipt bytes, output and source attribution; source checks reparse those retained bytes and reject a separately altered parsed-value record. Git commands clear inherited `GIT_`, `LD_` and `DYLD_` variables, suppress global/system Git configuration, disable replacement/graft lookup, and disable the fsmonitor and hooks configuration for these checks. This is not a sandbox against malicious Git binaries, repository-local configuration/metadata, loader behavior predating the process, or concurrent mutation. `git status` deliberately does not report ignored untracked files or empty directories; no claim is made that such files cannot affect later packaging. A normal fully populated index is required; sparse/skip-worktree checkouts fail closed. Commit signatures, remote origin, public availability, ancestry approval authenticity and archive-to-source provenance are not established. The trusted verifier `PUBLISH` list is not proof of what another tool will publish; archive/index validation is future work.

## Run

```sh
nu scripts/registry/git_attribution.nu \
  --receipt /absolute/path/to/approval.json \
  --registry /absolute/path/to/existing/registry \
  --output /absolute/path/to/new-output \
  --source /absolute/path/to/clean/checkout \
  --revision '<40 lowercase hex digits>' \
  --version '<candidate version>'
```

Success reports only receipt, fresh-output and Git attribution preflight. It creates no output. The receipt and path checks inherit the portable-stat limitations documented in `REGISTRY-NU-SLICE.md`; Linux/BSD and concurrent filesystem behavior require independent testing. Use `nu scripts/tests/test_registry_git.nu` for local synthetic Git repositories and `nu scripts/tests/test_registry_receipt.nu` for the previous slice. Neither test runs Cargo or contacts a network.

## Local evidence

On Nu 0.116.1/macOS, `nu scripts/tests/run_all.nu --filter registry` passed both focused files: 14 Git fixtures and 21 receipt/path fixtures. Synthetic Git cases include clean and dirty trees, hidden index flags, unrelated/nonexistent ancestors, altered receipt bytes/parsed value, committed crate/workspace mismatches, ambient Git overrides, replacement refs, grafts and the standalone CLI. A separate read-only `git cat-file` inspection of commit `24ebd23` confirmed all 21 expected manifests use workspace version `0.3.1` or an equal explicit version; it did not run full attribution on the real checkout. Thirteen selected mutations were caught: ten by assertions and three by test errors, with no survivors or timeouts in that selected set. No Linux runtime was available; these fixtures are not a Linux CI result.

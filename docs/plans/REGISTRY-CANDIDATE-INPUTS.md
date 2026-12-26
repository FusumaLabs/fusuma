# Preparing inputs for the 0.5.0 offline consumer rehearsal

**Status: read-only input composition only. No real 0.5.0 candidate, archive
producer, complete staged registry, successful consumer rehearsal or release
qualification is established here.** An operator must supply the inputs below;
this script does not manufacture an approval or fetch, publish, package, copy,
modify, or stage anything. A matching hash or archive VCS field does not prove
that the archive was produced from the commit or uploaded to any registry.

## Required inputs

1. A clean, fully populated checkout of the **actual release-candidate commit**,
   with committed workspace and all `PUBLISH` crate versions at 0.5.0, committed
   root lockfile, and `scripts/project.nu` byte-identical to this verifier's
   copy. It must remain unchanged, including ignored packaging inputs. At base
   `6cec0de8082ce9e525ee489cb5f46cb4262143da` the workspace is still 0.4.0;
   that commit cannot satisfy this preflight for 0.5.0.
2. A real, separately supplied local approval assertion: JSON with exact
   `source_revision`, `version`, nonempty unique full `accepted_commits`,
   `accepted_by`, and `acceptance_reference`. These are operator assertions,
   not authenticated attestations. Do not invent an acceptance to make the
   verifier pass; accepted commits must be ancestors of the candidate. This is
   a local input, not a request for a report or contact with Astra.
3. A trusted candidate archive directory containing exactly the 21
   `<name>-0.5.0.crate` files and an `index/` directory. A separate JSON
   manifest supplies the exact source revision/version and a `packages` map
   containing exactly the 21 candidate names and each archive's SHA-256.
   Each archive must contain Cargo-normalized `Cargo.toml` and a matching clean
   `.cargo_vcs_info.json` with `crates/<name>` path. See
   [archive identity](REGISTRY-ARCHIVE-IDENTITY.md) for precise rules.
4. A Cargo **local-registry text index**, not Cargo's binary sparse `.cache`,
   under `index/`: exactly the 0.5.0 row for each candidate and exactly the
   third-party package/version rows selected by the candidate's committed root
   `Cargo.lock`. Index rows must include dependency metadata matching archive
   manifests as required by [archive contents](REGISTRY-ARCHIVE-CONTENTS.md).
   Do not copy the full public registry index: extra third-party rows and extra
   candidate versions violate the current inventory contract. Do not fabricate
   dependency or feature rows merely to pass a check.
5. A **separate** directory containing exactly the third-party archives for
   those locked registry packages, with bytes matching lock and index checksums.
   Candidate archives cannot be mixed into it. Completeness is relative to the
   workspace lock, not to all dependencies a future consumer might require.
6. An absent output **sentinel** path outside the source checkout and registry.
   Attribution rechecks require that path to stay absent for the entire chain.
   If a later rehearsal creates a destination, use a *different* fresh path for
   it; using the sentinel itself would make the next attribution recheck fail.
   The verifier checks freshness, not exclusive creation or path reservation.
   Use trusted tools and a private, bounded, non-concurrently-mutated filesystem.
   See the linked contracts for path, tar and host restrictions.

## Composed read-only check

After independently preparing and inspecting the actual inputs, from a verifier
checkout whose `scripts/project.nu` matches the candidate's committed file:

```sh
nu scripts/registry/candidate_inputs.nu \
  --receipt /absolute/path/approval.json \
  --registry /absolute/path/candidates \
  --output /absolute/path/new-output \
  --source /absolute/path/clean-candidate-checkout \
  --revision '<full-candidate-commit>' \
  --manifest /absolute/path/candidate.json \
  --third-party /absolute/path/third-party-archives
```

This invokes the existing Git attribution, archive identity, index identity,
third-party and archive-content verifiers in order. It reads and rechecks their
inputs; it creates no output. Success is **content consistency only**, not Cargo
resolution or provenance/publication evidence. Its exported
`verify-candidate-inputs` function returns the live `verify-archive-contents`
record; a caller must pass that same live record directly into a separately
qualified rehearsal adapter, rather than substituting a JSON success claim.
That adapter and its execution are distinct work; neither is implemented by
this entry point. The versions and accepted-commit assertions remain subject to
independent approval and exact-release-SHA qualification.

## Missing producer and checks

There is currently no verified, reproducible producer in this path for the real
21 candidate archives, the normalized candidate index rows, and the complete
third-party inventory. `cargo +1.90 package --help` confirms `--offline`,
`--locked`, `--no-verify` and `--list` exist, but does **not** establish that a
0.5.0 workspace can be packaged offline in publication order when its internal
0.5.0 dependencies have not shipped. Nor does `--no-verify` prove resolution or
archive provenance. An isolated, guarded packaging/index construction and
independent comparison against actual Cargo behavior must be designed and run
on the exact candidate before claiming that these inputs exist. Do not replace
missing rows with 0.4.x data, use a stale bump, or publish to bootstrap them.

The current content gate compares dependency declarations but does not bind
all index feature/schema/links fields to embedded manifests or establish
semver/target evaluation, signatures, independent provenance, source/archive
identity, network isolation, all features, compilation, public registry state,
or release readiness. `index_semantics.nu` offers additional literal checks,
but they are not automatically bound into this chain. The existing inventory
can reject legitimate consumers needing crates absent from the root lock;
failures must be investigated, not bypassed. Native system tar, Git and the
verification code must be trusted, and macOS results do not prove Linux parity.

## Synthetic check

`nu scripts/tests/test_registry_candidate_inputs.nu` constructs a tiny local
synthetic repository, 21 synthetic archives and rows, and an empty third-party
inventory under the worktree. It checks the composed chain succeeds, a modified
archive fails, and no output is created. This does not package or test real
Fusuma crates or exercise actual consumer resolution.

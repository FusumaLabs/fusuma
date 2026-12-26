# Preparing inputs for the 0.5.0 offline consumer rehearsal

**Status: no real 0.5.0 candidate, complete staged registry, successful
consumer rehearsal or release qualification is established here.** The
read-only input composer does not manufacture an approval or fetch, publish,
package, copy, modify, or stage anything. A separate bounded Cargo packaging
helper is available, tested on a small synthetic workspace only. A matching hash or archive VCS field does not prove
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

There is currently no verified end-to-end producer in this path for the real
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

## Offline third-party inventory selection

`stage_third_party.nu` implements one bounded part of the missing producer. It
selects the crates.io packages identified by a supplied Cargo.lock from an
independently supplied **text** index and flat archive directory, copies only
matching rows and checksum-matched archives to a freshly created directory, and
runs the existing third-party inventory validator over those copies. No index
metadata is inferred: selected JSON lines are carried over, including optional,
renamed and target-specific dependency declarations. Source rows may contain
other versions; output rows contain the selected versions only. It also checks
that each resolved lock dependency is present in the corresponding declaration.

```sh
nu scripts/registry/stage_third_party.nu \
  --lock /absolute/path/clean-candidate/Cargo.lock \
  --index /absolute/path/local-text-index \
  --archives /absolute/path/local-archive-cache \
  --destination /absolute/path/fresh-third-party-stage
```

The parent of the fresh destination must already exist and must be private; a
failure after creation leaves an incomplete directory which must not be used or
reused. Inputs and parent must be trusted, bounded and stable with no concurrent
writers; it refuses symlinks in selected index paths and archive files but does
not provide a sandbox against concurrent replacement. The script does **not**
bind the supplied lockfile to Git. Perform the complete `candidate_inputs.nu`
preflight after separately assembling the candidate registry and copying the
staged `index/` entries into its `index/` without overwriting candidate rows;
pass the staged `third-party/` directory separately. Use the actual committed
lock and ensure the verifier's absent output sentinel is a different path from
both this stage and the later rehearsal destination. Staging does not create
`config.json` or candidate rows. A successful inventory is neither the complete
archive-content check nor Cargo consumer resolution, and does not prove the
source index is authentic, that archives were downloaded from any particular
registry, or that anything was published.

The tool supports only the existing verifier's crates.io and lock-format subset.
It rejects unsupported sources, missing/duplicate selected rows, checksum or
lock-graph mismatches, nonregular selected inputs, and an existing destination.
The locally supplied inventory can be incomplete even if it matches the
workspace lock: a later consumer can need crates missing from that lock. The
existing content gate can also reject legitimate inputs whose manifests use
unsupported declarations; do not bypass it.

A small local synthetic two-crate workspace was tested with Cargo 1.90 using
`generate-lockfile --offline`, then `package --offline --locked --no-verify`
in dependency order. The first package succeeded, while packaging the second
failed because the first 0.5.0 package was not present in the crates.io index.
That demonstrates why just packaging in order does not bootstrap the index; it
is not proof that a properly configured staged local registry cannot work. No
real Fusuma candidate packages were generated. Candidate archive/index
production and independent Cargo behavior/manifest equivalence remain open.
The synthetic Nushell suite covers retained index bytes, renamed optional target
dependencies, multiple locked versions, checksum and missing/duplicate inputs,
symlinked components, unsupported sources, and failure after partial staging.

## Bounded Cargo archive production

`package_candidates.nu` invokes installed Cargo **1.90.0** once, selecting all
21 `PUBLISH` members with explicit `--package` options, `--offline --locked
--no-verify`, and a fresh caller-named Cargo target directory. It checks the
workspace version is 0.5.0 and requires exactly the expected archive filenames
in that target's `package/` directory. It never uploads, hand-repacks, creates
index rows, or writes a release receipt. No real Fusuma 0.5.0 archive has been
produced or validated with this helper.

On a private, trusted host after independently preparing the actual **clean
release-candidate checkout**, an operator can attempt:

```sh
nu scripts/registry/package_candidates.nu \
  --source /absolute/path/clean-candidate-checkout \
  --cargo-home /absolute/path/private-offline-cargo-home \
  --destination /absolute/path/fresh-cargo-target
```

The destination parent must exist, be private, and not overlap the source or
Cargo home; the destination must not already exist. An error leaves a possibly
partial destination that must not be used or reused. The supplied offline Cargo
home must already contain all required dependencies and index metadata. Cargo
configuration, inherited environment, the checkout (including ignored inputs),
filesystem, rustup and installed toolchain are trusted, stable and free of
concurrent writers. `--offline` is not an OS network sandbox. The helper does
not prove Git identity, archive provenance, dependency authenticity,
reproducibility, or compiler/feature success. `--no-verify` deliberately skips
Cargo's compile verification; the existing attribution, archive, index, content
and consumer gates remain mandatory and are not bypassed. The generated
`package/` directory is not yet a complete candidate registry: independently
produce and validate the index and manifest, and do not conflate an archive
with publication. The release commit must still be qualified exactly.

`FUSUMA_TEST_RUST_190_PACKAGE=1 nu scripts/tests/test_registry_package_candidates.nu`
uses a fresh empty Cargo home and a synthetic two-crate workspace. Packaging its dependent alone fails
with the unpublished dependency absent; selecting both packages in a single
Cargo 1.90 offline, locked invocation succeeds, and the dependent's normalized
manifest contains the versioned registry dependency without its local path. It
also checks reuse and source-overlap rejection, duplicate names, and a mismatched
expected archive version, plus stale lock rejection. This is a feasibility demonstration, not proof the
actual 21 crates, their feature combinations, or their third-party inventory
will package or resolve offline.

### Rehearsal-only candidate index rows

Once the **actual final candidate** has been locally packaged and its inputs
have been bound to that commit, a fresh candidate-only row directory can be
produced (this command does not produce candidate archives or publish):

```nu
nu scripts/registry/candidate_index_rows.nu --archives <cargo-package-directory> --destination <fresh-directory> --version 0.5.0
```

Rows are derived from each Cargo-normalized archive manifest, with archive
SHA-256, renamed/target/optional dependencies and v2 feature definitions. The
existing independent archive dependency and feature/links comparators must
accept the generated row before it is returned. The helper requires a private,
trusted, bounded and stable filesystem, regular archives, and a trusted system
`tar`. Its destination must not exist, overlap the archives, or be reused after
failure. It does not create `config.json`, third-party rows, a complete local
registry, an attribution receipt, or a release receipt. Merge only through a
separately verified candidate/index/inventory assembly, and re-run all bound
checks: these locally generated rows do **not** show what a remote registry
published. Git provenance, feature coverage, compilation and the full 0.5.0
21-prefix run remain separate gates.

`FUSUMA_TEST_RUST_190_INDEX=1 nu scripts/tests/test_registry_candidate_index_rows.nu`
uses Cargo 1.90 to create two synthetic unpublished crates, then resolves an
actual locked offline consumer through the generated rows with a renamed,
optional target dependency, links, and v2 `dep:`/weak-feature expressions. It
also verifies that omitting the dependency index entry in a fresh Cargo home
fails. This fixture is not the final candidate and is metadata-only.

## Local assembly of prepared inputs

`assemble_local.nu` combines already-prepared candidate archives, generated
candidate-only rows and the separately staged third-party index/archive tree.
It requires the independently supplied local approval assertion and archive
inventory described above; it never creates, modifies or authenticates them.
It verifies the exact clean Git checkout and version before writing, requires a
fresh destination outside every input, and leaves any partial destination
unusable after failure. The attribution output sentinel must stay absent and
must differ from both the assembly and later rehearsal destinations.

```nu
nu scripts/registry/assemble_local.nu --receipt <local-approval.json> --source <clean-checkout> --revision <full-sha> --manifest <candidate-inventory.json> --candidate-archives <candidate-archive-dir> --candidate-rows <candidate-row-dir> --third-stage <third-party-stage> --sentinel <absent-sentinel> --destination <fresh-assembly>
```

The assembler checks the exact candidate archive and row sets, regenerates and
compares candidate rows against their archives, rejects candidate/third-party
index path collisions, copies independently supplied third-party index **bytes**
unchanged, and runs the existing full `verify-candidate-inputs` chain on the
assembled result. It also checks input snapshots and output bytes. It writes a
local-only dummy download URL in `registry/index/config.json`; this is not an
assertion about any official registry. Its exported `assemble` returns the live
content-verification record for `rehearse`; the CLI only reports consistency,
not a serializable or authenticated receipt. The source, receipt, tools,
private filesystem, stable inputs, and absence of concurrent writers remain
trusted assumptions, as in the underlying validators. An omitted or incorrect
third-party inventory, source binding, archive checksum, or dependency content
is rejected by those validators; no claim of independent archive provenance,
Cargo execution, consumer compilation, public registry contents, or release
qualification follows from assembly. The caller must separately stage and
verify the exact committed candidate and run the complete prefix rehearsal.

`nu scripts/tests/test_registry_assemble_local.nu` exercises 21 synthetic
candidate archives and one synthetic locked third-party archive, including
source dirtiness, conflicting and missing rows, modified bytes, and later
recheck failure. It does not package or qualify the real 0.5.0 candidate.

### Local candidate archive inventory

`candidate_inventory.nu` produces the archive inventory expected by the
existing attribution and assembly chain. It requires the **separately supplied**
local approval assertion; it never creates or authenticates that assertion. It
compares the complete staged row set with rows independently reconstructed from
the candidate archives, reads the clean exact-commit checkout, and runs the
existing archive identity verifier against all 21 archive digests and embedded
VCS identities. It writes deterministic JSON in a fresh private destination,
reads it back, and repeats both archive and row checks. The attribution sentinel
must stay absent and must be outside this destination.

```nu
nu scripts/registry/candidate_inventory.nu --receipt <local-approval.json> --source <clean-checkout> --revision <full-sha> --archives <candidate-archive-dir> --rows <candidate-row-dir> --sentinel <absent-sentinel> --destination <fresh-inventory-dir>
```

The manifest is `<fresh-inventory-dir>/manifest.json`. If any command fails,
treat the entire destination as incomplete and do not use or retry it: failure
may leave pending or final bytes. As with the underlying validators, the Git
checkout, approval, archive inputs, tools, and private filesystem must be
trusted and stable without concurrent writers. Hashes and embedded VCS claims
bind observed bytes but do **not** prove where the archives came from, that any
crate was published, or that a consumer compiled. Qualification still requires
the independently verified candidate, complete registry assembly and real
21-prefix rehearsal. `nu scripts/tests/test_registry_candidate_inventory.nu`
exercises only synthetic archives, rows, Git and approval.

### Optional sparse-cache text row extraction

`scripts/registry/sparse_cache_rows.nu` reads a caller-selected Cargo sparse
index `.cache` directory without modifying it. For each crates.io package in
an exact supplied lockfile, it copies only the selected raw JSON row to a fresh
text-index directory; `stage_third_party.nu` can consume that directory along
with independently checksum-verified local archives. Example (paths are
placeholders, not a release recipe):

```sh
nu scripts/registry/sparse_cache_rows.nu --lock /private/source/Cargo.lock --cache /private/cargo/registry/index/INDEX-ID/.cache --destination /private/fresh-text-index
nu scripts/registry/stage_third_party.nu --lock /private/source/Cargo.lock --index /private/fresh-text-index --archives /private/archive-cache --destination /private/fresh-third-party-stage
```

This is deliberately pinned to the observed binary header `03 02 00 00 00`,
a nonempty `etag: ` or `last-modified: ` validator, and NUL-delimited
version/JSON pairs with a trailing NUL. The format is Cargo implementation
detail, not a stable registry protocol; unsupported variants are rejected.
All rows in a selected cache file must be well-formed, unambiguous and agree
with their version keys. Selected row checksums must match the lockfile. Input
files and the output are re-read; the source and private output parent must
remain trusted and stable against concurrent mutation. An error after creation
leaves a partial output that cannot be reused. Size limits are 32 MiB per cache
file or lockfile. The extractor does not create config.json; the staging adapter
creates its own synthetic one.

The fixture checks exact row preservation, multiple locked versions, malformed
and duplicate input, mismatched checksums, symlinks, overlapping destinations,
and integration with `stage-third-party`. A read-only parse of the local Cargo
cache's `semver` entry was also checked. The full Fusuma lockfile/cache was
**not** extracted or staged, and local cache data does not prove authenticity,
published state, archive provenance, locked consumer resolution, or release
qualification. The cache's format or contents may not support all entries in a
particular Cargo installation; validation may be slow because every version in
each selected file is strictly parsed.

## Assembly-to-rehearsal handoff

After packaging the **final committed candidate**, supplying an independent
approval assertion, generating its inventory and candidate rows, and staging
its locked third-party inputs as above, the following command passes the live
verification record directly from assembly to the offline Cargo rehearsal:

```nu
nu scripts/registry/assemble_rehearse.nu \
  --receipt /private/approval.json --source /private/clean-candidate \
  --revision <full-candidate-sha> --manifest /private/candidate-inventory.json \
  --candidate-archives /private/cargo-package-directory \
  --candidate-rows /private/candidate-rows --third-stage /private/third-party-stage \
  --sentinel /private/absent-attribution-sentinel \
  --assembly /private/fresh-assembly --rehearsal /private/fresh-rehearsal \
  --cargo /absolute/path/to/1.90.0/bin/cargo --rustc /absolute/path/to/1.90.0/bin/rustc
```

All three leaf paths must be absent, distinct (including through parent aliases),
outside each input tree, and have existing directory parents. The rehearsal
path additionally obeys the existing simple-absolute-path constraint. The
sentinel stays absent throughout; never reuse it as a destination. The command
uses the existing assembler and verifier, does not create approval, fetch,
write to a registry, compile, tag or publish. It assumes trusted stable inputs,
tools and a private filesystem. Failure can leave an unusable partial assembly
or rehearsal directory; inspect rather than reuse it. A local metadata receipt
is neither archive provenance nor release qualification. No real 0.5.0
candidate has been rehearsed by adding this command. The lightweight synthetic
`test_registry_assemble_local.nu` tests path alias and approval rejection and
reaches the rehearsal tool check; it does not run all 21 prefixes through this
new command. The independent opt-in synthetic 21-prefix adapter test remains a
separate check.

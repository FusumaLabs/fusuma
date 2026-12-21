# Nushell registry archive identity slice

This read-only slice extends `REGISTRY-GIT-ATTRIBUTION.md`; it is **not** a registry resolution check or release authorization. No Python or Cargo is used. It requires trusted, bounded, non-concurrently-mutated archives, filesystem, Git metadata, verifier code and system `git`/`tar`. The archive manifest and receipt are operator-provided assertions, not authenticated attestations.

The candidate manifest is UTF-8 JSON with this shape (the actual `packages` object must contain exactly the 21 names from `PUBLISH`):

```json
{
  "source_revision": "<full approved 40-digit lowercase Git commit>",
  "version": "<approved version>",
  "packages": { "<crate name>": "<64 lowercase hex SHA-256 of archive bytes>" }
}
```

`scripts/registry/archive_identity.nu` first rechecks the attribution and validates this manifest with duplicate-key-aware JSON. It binds its revision/version and exact package-name set to the retained approval and the committed inventory already checked by attribution. The registry directory must have exactly the expected `<name>-<version>.crate` names among its case-insensitive `.crate` entries; those files must be regular files, not symlinks. Each is hashed before and after inspection and checked against the manifest. The compressed archive is listed without extraction to disk: the visible tar members must have unique normalized paths beneath that archive's expected root, contain no dot/parent traversal, control characters or backslashes, and be regular files or directories. Each expected `Cargo.toml` and `.cargo_vcs_info.json` must occur exactly once as a regular file. Their contents must identify the approved crate/version and expected Git revision, source path and clean VCS flag; duplicate JSON keys are rejected. The checks deliberately reject links and some otherwise valid archive names rather than interpreting ambiguous entries.

`verify-archives` retains the exact validated candidate-manifest bytes and rechecks them and the attribution after inspecting the archives; `recheck-archives` repeats the checks. SHA-256 is used as a practical byte-identity fingerprint, not a signature, independent provenance proof or guarantee of collision impossibility. `.cargo_vcs_info.json` is archive-supplied data and can be forged. Exact archive hashes do not establish that its contents were built from the asserted commit, were published, or can resolve. The slice does not check the registry index, checksums against an independent authority, dependency edges/publish order, consumer resolution, normalized archive reproducibility, executable, adapter, or public registry state. It makes no claim about tar data not exposed by the system tar listing, such as ignored trailing bytes.

The system tar and loader environment are trusted; inherited tar/gzip and dynamic-loader variables are cleared for tar. This is **not a sandbox for hostile archives**: listings and extracted metadata are buffered, with no compressed/uncompressed size or decompression-work limit. Use only bounded trusted inputs under an external resource watchdog. A malicious filesystem can swap content between operations, and a same-byte replacement is not detected as a different filesystem object. The inherited attribution/path/stat limitations still apply. The test only covers macOS `bsdtar`; GNU tar/Linux, BSD hosts and the real candidate archives require independent verification.

## Run

```sh
nu scripts/registry/archive_identity.nu \
  --receipt /absolute/path/to/approval.json \
  --registry /absolute/path/to/candidate-registry \
  --output /absolute/path/to/new-output \
  --source /absolute/path/to/clean/checkout \
  --revision '<approved full commit>' --version '<approved version>' \
  --manifest /absolute/path/to/candidate.json
```

A successful message states the narrow scope and explicitly says signatures, index, resolution and Cargo are not verified. Nothing is staged or written by the verifier. `nu scripts/tests/test_registry_archive.nu` creates only tiny synthetic local Git repositories and tarballs, not Cargo packages.

## Local evidence

Based on locally available commit `359a20abb2d35ac63e25aced925b356a102c571b`, `nu scripts/tests/run_all.nu --filter registry` passed on Nu 0.116.1/macOS: 9 archive, 14 Git attribution and 21 receipt/path tests. Archive fixtures include missing/extra/symlink files, altered hashes, duplicate and wrong-root tar members, nested duplicate JSON, forged VCS identity, malformed archives with a matching digest, repeat checks and the standalone CLI. Eleven selected source mutations were caught by assertions; none survived or timed out in that set. No actual packaged archive, Linux tar, Cargo, registry resolution or network was exercised.

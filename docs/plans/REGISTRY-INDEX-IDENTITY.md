# Nushell staged Cargo index identity slice

This read-only slice extends `REGISTRY-ARCHIVE-IDENTITY.md`. It does **not** stage a registry, run Cargo, resolve dependencies, verify signatures or establish provenance/publication. It accepts a previously verified archive/attribution record and rechecks that chain before and after reading the index. The index must be a Cargo **local-registry** text index under `<registry>/index`, not Cargo's binary `.cache` format. Its contents and filesystem must be trusted, bounded and stable throughout inspection.

`scripts/registry/index_identity.nu` scans every file under the index without following symlinks. `index` and intermediate directories must be real directories; entries must be regular files or directories with lowercase Cargo-index path components. The optional root `config.json` is retained as bytes but not parsed or otherwise validated. Every other file must contain one nonempty JSON object per line, with valid UTF-8 and recursively duplicate-key-free JSON. Each row's `name` and `vers` must be strings, its file path must match Cargo's lowercase index-path rule (including one-, two- and three-character names), and repeated versions in a file are rejected. This full scan intentionally rejects malformed or noncanonical *third-party* entries too, so candidate rows cannot be hidden in another package's file. Multiple distinct versions of unrelated third-party crates are allowed.

Exactly one row for each of the 21 `PUBLISH` crates must appear, at its canonical path, with exact approved lowercase name and version, an absent or `false` `yanked` field, and a `cksum` exactly matching the already verified archive SHA-256 manifest. **Other versions of these candidate crates are deliberately rejected**, even if valid in a broader index; this is a strict staged-candidate invariant. Extra unrelated third-party crate rows are not candidate entries and are allowed. Fields other than the listed identity fields are not semantically validated, so `deps`, registry sources, features, publish order and wgpu are not checked.

`verify-index` returns the exact bytes and relative paths of every index file and checks the same snapshot again; `recheck-index` repeats archive/receipt/source checks and compares a newly validated snapshot byte-for-byte, including `config.json`. Added, removed or rewritten index files and reordered records are detected; symlinks are rejected. A same-byte inode replacement is not detected, and the inherited trusted-filesystem and no-concurrent-mutation assumptions apply. A matching checksum is not a signature, independent attestation, cryptographic proof of source provenance, public-registry observation or proof Cargo can resolve the staged registry. The exact input bytes and JSON records are buffered in memory without a size limit; use bounded inputs and an external resource watchdog. Some benign indexes (for example candidate histories or symlinked indexes) are deliberately rejected.

## Run

```sh
nu scripts/registry/index_identity.nu \
  --receipt /absolute/path/to/approval.json \
  --registry /absolute/path/to/candidate-registry \
  --output /absolute/path/to/new-output \
  --source /absolute/path/to/clean/checkout \
  --revision '<approved full commit>' --version '<approved version>' \
  --manifest /absolute/path/to/candidate.json
```

Success reports only staged-index and archive identity; nothing is written. `inspect-index` is a lower-level helper taking caller-supplied values; it alone does **not** establish attribution. Use `verify-index`, `recheck-index`, or the CLI for the full chain. The previous slice's trusted tar and filesystem restrictions apply. Real packaged archives, actual staged registries, Linux and Cargo resolution require separate evidence.

## Local evidence

Based on locally available commit `bfd5994b4202a2902c70f308622aec33a1b14c4f`, `nu scripts/tests/run_all.nu --filter registry` passed on Nu 0.116.1/macOS: 7 grouped index, 9 archive, 14 Git attribution and 21 receipt/path tests. They cover canonical path lengths/case, third-party coexistence, wrong candidate name/version/checksum/yank, duplicate and extra versions, duplicate JSON keys, noncanonical/hidden records, invalid UTF-8 and malformed lines, symlink rejection, exact index recheck, and a full synthetic archive/receipt/Git chain plus the CLI. Ten selected source mutations were caught by assertions, with no survivors or timeouts in that selected set. Fixture tarballs and index records are synthetic; no real registry or Cargo was used.

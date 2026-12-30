# Tectum published-dependency snapshot guard

This **non-executing consistency check** is separate from the 21-prefix registry rehearsal and from release preflight. It is not a consumer build or release qualification. No 0.5.0 publication is assumed. The guard checks supplied Cargo lock and metadata against an independently audited list of crate names, versions and published archive SHA-256 checksums. It requires a `tectum-house-designer` workspace member whose resolved graph reaches both `fusuma` and `fusuma-platform-desktop`, the same exact approved version and crates.io source for every Fusuma-owned package in metadata and lock, matching checksums, and registry-style metadata IDs/manifest paths. Other Fusuma-prefixed packages fail unless explicitly in the release inventory; actual unrelated third-party graph structure is not authenticated.

Every supplied workspace manifest is parsed and any `[patch]` or `[replace]` is rejected. Fusuma dependency declarations with a path, git/alternative source, alternate registry, or missing source/path/registry metadata are rejected, including renamed dependencies (Cargo reports their package name). Each supplied Cargo config must be empty or contain only the reviewed settings `[profile.dev] debug = "line-tables-only"` and/or `[profile.dev.package."*"] debug = false`, with those exact value types. These settings match the profile-only config observed in Tectum; other profiles, package names, values, fields, empty intermediate tables and unfamiliar shapes are rejected, including source, registry, patch, build, environment and include settings. This is an allowlist of supplied bytes, not config discovery or a guarantee about merged config and environment. The guard checks the list of supplied manifests against metadata's root and all members, but cannot independently know that metadata, the manifest list, config discovery, or the effective environment is truthful. In particular source replacement can preserve a registry identity in Cargo's metadata: the operator must independently verify *all* effective ancestor and `CARGO_HOME` configs, environment variables, CLI flags, and unchanged inputs. Lexical paths do not prove filesystem identity, package bytes, or protection against concurrent changes. The registry source string and caller-approved checksums do not prove publication or that the resolved bytes match them. No network, Cargo, registry index lookup, or artifact extraction occurs.

For a later authorized published-version consumer run, independently obtain public registry index/archive checksums, collect **actual** `cargo metadata --locked --format-version 1` from the exact selected Tectum checkout and desired features, its unchanged lockfile and all member/root manifests, and audit every effective config and environment. Supply a JSON spec like:

```json
{
  "version": "0.5.0",
  "allowed": [
    {"name": "fusuma", "version": "0.5.0", "checksum": "<64 lowercase hex from independently reviewed published index>"},
    {"name": "fusuma-platform-desktop", "version": "0.5.0", "checksum": "<64 lowercase hex>"}
  ],
  "lock": "/absolute/audited/Cargo.lock",
  "metadata": "/absolute/audited/metadata.json",
  "manifests": ["/absolute/tectum/Cargo.toml", "/absolute/tectum/crates/tectum-house-designer/Cargo.toml"],
  "configs": []
}
```

This abbreviated example is intentionally **not runnable**: the allowed list must include every selected Fusuma-owned package and manifests every workspace member. Checksums are placeholders, not approved values. After completing the lists from independent evidence, run `nu scripts/ci/tectum_published_guard.nu /absolute/audited/spec.json`. Success emits `audited-snapshot-consistency-only`, the approved identities, and hashes of the checked input bytes. Capture stdout only on zero exit. It makes no claim that the JSON was emitted by Cargo, that the selected features built, or that Tectum ran. Run an independently audited locked build and real application/device acceptance after actual publication; never point the consumer at this checkout or `main` as a substitute. Retain the snapshot and guard output and bind them to the actual build separately.

`nu scripts/tests/test_tectum_published_guard.nu` covers synthetic matching evidence and explicit wrong source, path/git dependency, lock checksum/version, metadata identity/manifest, disconnected graph, malformed/duplicate JSON, missing workspace manifest, patch/replace, and allowed and rejected config shapes. The profile fixtures are synthetic and do not establish that the real Tectum snapshot was checked or that version 0.5.0 exists.

# Offline consumer receipt: bounded first-prefix slice

This is a **pure, read-only consistency checker for an externally supplied receipt**, not a Cargo runner, a registry resolver, a signature verifier or a release authorization. No network, Cargo, archive staging, package build or publishing is performed. A matching receipt is self-reported data: it does not prove a command ran, that it ran offline, that the displayed environment was complete, that a tool binary produced the output, or that a registry was used. SHA-256 fingerprints are not signatures or independent provenance.

## Boundary and inputs

The original pure slice was prepared against `96467a4`, before the index verifier landed. `check-receipt` alone still trusts caller-supplied policy; it does not validate the index or compute its fingerprint. The separate [indexed adapter](REGISTRY-INDEXED-RECEIPT.md) now rechecks a supplied source/archive/index record and binds the expected revision, version, `tsubo` archive SHA-256, registry path and index-snapshot fingerprint to that chain. Both interfaces accept independently chosen exact Cargo/rustc version strings and binary SHA-256 values; neither reads or hashes either executable. An execution adapter must bind those claims to observed tool binaries and establish a controlled offline environment. A matching receipt must not be reported as a successful Cargo resolution or proof of provenance.

`check-receipt` in `scripts/registry/consumer_receipt.nu` takes two Nu records:

- `evidence` contains binary bytes under exactly `receipt`, `manifest`, `lock`, `metadata`, `config` and `source`. It validates bounded byte lengths, retains the exact bytes, rejects duplicate JSON keys/invalid UTF-8, and requires receipt SHA-256 values for each other artifact to match those bytes.
- `expected` contains exactly `revision`, `version`, `archive_sha256`, `index_sha256`, `cargo_version`, `rustc_version`, `cargo_sha256`, `rustc_sha256`, `consumer_root`, `registry`, `cargo_home` and `target`. Hashes are full lowercase SHA-256, revision is a full lowercase 40-hex commit, tool strings must identify Rust/Cargo 1.90.0, and paths must be simple distinct non-nested absolute POSIX spellings. Path checks are lexical only: no existence, symlink, case-alias, ancestor config or filesystem identity checks occur.

The receipt JSON must be an object with exactly `schema = "fusuma-offline-prefix-receipt-v1"`, matching `revision`, `version`, `index_sha256`, tool version and binary-hash claims, `prefix = 1`, `crates = ["tsubo"]`, `cwd = consumer_root`, exit code 0, and `argv = ["cargo", "+1.90", "metadata", "--offline", "--locked", "--format-version", "1"]`. The claimed selected environment must be exactly `CARGO_NET_OFFLINE = "true"`, `RUSTUP_TOOLCHAIN = "1.90"`, `CARGO_HOME = cargo_home` and `CARGO_TARGET_DIR = target`. The selected environment record does not prove no other variables existed. Its `artifacts` object has exactly the SHA-256 values of the other five byte inputs.

The checker parses the consumer manifest and Cargo config as TOML and demands a simple standalone `candidate-consumer` workspace with precisely `tsubo = { version = "=<candidate version>", default-features = false }`, no other manifest fields, and exactly a crates.io-to-local-registry replacement plus `net.offline = true`. The consumer source must be exactly `fn main() {}\n`. The version-4 lock must contain exactly the root and one `tsubo`, with the expected crates.io source, version and archive checksum. Strict Cargo metadata must report the same two identities, an isolated root and Cargo-home registry source path, one exact root-to-`tsubo` resolved edge and no selected features or transitive nodes. Candidate package dependency declarations, if present, must be registry-sourced dev dependencies. The parser does **not** prove that the declared JSON came from Cargo or independently verify every metadata field. This intentionally narrow shape is specific to the current dependency-free first prefix and rejects broader graphs rather than assuming them safe.

`recheck-receipt` demands byte-for-byte equality of the original receipt and all artifact inputs before checking again. It performs no file I/O. Both functions return `outcome = "self-reported-consistency-only"`; callers must not promote it to a pass without actual independently controlled execution and source/index verification.

## Full inventory plan, not completed resolution

`prefix-plan` returns the complete `PUBLISH` order as 21 records, each with the prefix ordinal, newly added crate, cumulative exact names and `status = "not-run"`. The checker validates only the first prefix's receipt format, and **leaves every prefix, including the first, marked not run**. For a future approved run, independently validate index/archive dependency edges (including optional, target, renamed and dev requirements), prepare an isolated offline registry view, remove candidate entries then add one in order, record exact command/tool/lock/metadata/source/config and independently controlled environment, and verify every prefix's package sources, versions and archive checksums. Then separately check the full desktop GPU consumer, actual adapter, public registry state, independent artifact provenance, release gates and owner acceptance. None is completed by this slice.

## Local evidence and limits

Based on local commit `96467a4a1c6e1ad6fb5ca172248a4ea022a0d5ee`, `nu scripts/tests/test_registry_consumer_receipt.nu` passed 8 grouped pure in-memory fixtures on Nu 0.116.1/macOS. Fixtures reject changed tool/source/index claims, paths, flags, artifact bytes, consumer overrides, lock checksums/sources, metadata graph/source/path mismatches, malformed/duplicate JSON and oversized input. Eleven selected source mutations were caught by assertions; none survived or timed out in that selected set. A separate local pure compatibility check parsed the saved historical `9549e2d` prefix-01 metadata, manifest and lock with a **synthetically constructed** receipt and tool/command claims; its successful shape check is not a new Cargo run or proof of `--locked` execution. No current candidate, Linux, network, GPU, actual staging or Cargo execution was tested.

## Opt-in 0.5.0 execution adapter

`scripts/registry/offline_rehearsal.nu` adds `rehearse`, a **local Cargo
metadata rehearsal**, not a release approval. Its input is the live record
returned by `verify-archive-contents` (not a JSON file supplied by the caller),
a new absolute destination under a private, symlink-free directory, and the
absolute paths of trusted Cargo and rustc 1.90.0 binaries. Obtain the content
record through the existing attribution, archive, index, third-party and archive
content verification APIs; their limitations still apply. The verified source
and archives must be version 0.5.0, and the approved source revision is carried
into the output. This adapter does not generate or publish archives.

For each of the 21 `PUBLISH` prefixes it constructs a separate verified
local-registry view, consumer and Cargo home. It generates an offline lockfile,
then actually runs `cargo metadata --offline --locked --format-version 1` with
that lock, no inherited Cargo or loader environment, an explicit rustc, and
crates.io replaced by that prefix's local registry. Each consumer pins every
prefix crate exactly with default features disabled. The adapter checks the lock
was unchanged, rechecks the registry view and content, and checks all selected
packages, checksums, sources and graph edges against the bound inventory. A
failure leaves diagnostic files but produces no successful receipt; only after
all 21 pass does it save `receipt.json`. It records tool versions and SHA-256
hashes, source revision, command arguments, output hashes and the prefix list.
The receipt also records SHA-256 fingerprints of the exact approval assertion bytes, candidate archive inventory bytes and committed workspace `Cargo.lock` bytes, plus the existing order-independent fingerprint of the complete verified text-index snapshot. `check-rehearsal-inputs` compares those four fields against separately supplied bytes; it does not itself validate the inputs, authenticate the receipt, or establish that a rehearsal ran. The content chain is rechecked before and after the rehearsal. A matching fingerprint binds observed bytes, not an approving identity or archive origin. These are local observations, **not signatures or independent provenance**.

The isolation assumes trusted tool binaries and a private, non-concurrently
modified filesystem; it is not an OS network sandbox or an adversarial archive
sandbox. Tool hashes do not independently establish official toolchain origin.
The materializer and content checker have the limitations in
[REGISTRY-ARCHIVE-CONTENTS.md](REGISTRY-ARCHIVE-CONTENTS.md), including index
feature fields not being independently reconciled against archive manifests.
The third-party inventory is bounded by the committed workspace lock; a real
consumer that needs an unlisted package fails rather than falling back online.
Each prefix uses a separate registry copy and Cargo home: check disk headroom
beforehand. The tool does not compile packages, exercise optional/default
features, test a full desktop GPU consumer, establish real registry publication,
or qualify a release. Independently validate the exact candidate and review
all outputs before relying on the result.

`nu scripts/tests/test_registry_offline_rehearsal.nu` covers all 21 generated
manifest shapes. `FUSUMA_TEST_RUST_190=1 nu scripts/tests/test_registry_offline_rehearsal.nu`
additionally requires installed Rust 1.90 and checks a **single synthetic**
tsubo archive with real Cargo 1.90 lock generation and locked offline metadata.
The real fixture is explicitly reported as not run without that opt-in. It tests a corrupted lock checksum
and failure when a future crate is absent.

`FUSUMA_TEST_RUST_190_FULL=1 nu scripts/tests/test_registry_rehearsal_full.nu`
constructs a separate **synthetic** verified set of 21 tiny 0.5.0 archives,
with each package after the first depending on its predecessor. It runs the
actual `rehearse` orchestration, checks the receipt and per-prefix lock and
metadata hashes, checks future archive and index entries are absent, and checks
the resolved predecessor dependencies. A second verified synthetic set makes
the first package depend on the future second package; lock generation must
fail for prefix 1 and no receipt or prefix 2 may appear. This full fixture passed
locally with Cargo and rustc 1.90.0 on macOS; on the earlier implementation it
took roughly 33 minutes because the bound chain repeatedly rereads all archives.
The materializer now encloses its pure plan and file operations between two
full-chain checks per call instead of repeating checks around each pure plan;
the independent prefix graph check and final receipt check remain. The full
fixture must be rerun before claiming its new elapsed time. It removes its own
fixture files on success. Routine test runs print that the full fixture was not
run unless opted in.

Neither synthetic fixture is the actual 0.5.0 candidate rehearsal. No real
candidate prefix run, release bump, or release publication was performed as part
of the adapter implementation.

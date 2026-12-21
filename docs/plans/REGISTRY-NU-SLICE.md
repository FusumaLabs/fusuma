# Nushell registry receipt and output preflight slice

This is a **read-only, independently runnable slice**, not a complete registry verifier or a release authorization. It is a Nushell implementation, not a wrapper around the earlier Python experiment. It does not create an output directory, copy archives, run Cargo, inspect Git ancestry/workspace version, check archive provenance/indexes/dependency graphs/wgpu, launch a GPU example, contact a registry, or establish that a version is unpublished. The release hold and all remaining verification gates still apply.

## What it checks

`scripts/registry/receipt.nu` exports:

- `strict-json`: reject invalid UTF-8 by exact byte roundtrip, require Nushell's strict JSON syntax, and scan object keys recursively for duplicates after decoding JSON escapes. Duplicate names are rejected even when one uses `\u` escapes or a surrogate pair; the same key in different objects is permitted. It returns both the parsed value and the **exact input bytes**.
- `recheck-receipt`: require byte-for-byte equality with that retained receipt, not merely semantic JSON equivalence.
- `assert-fresh-output`: reject an existing output (including dangling symlinks), parent-traversal components, non-directory/dangling ancestors, and paths at/below the input registry. It resolves the nearest existing output ancestor and compares each resolved ancestor's device/inode with the registry, detecting symlink and case-insensitive aliases. It performs no writes. `/usr/bin/stat` (or `/bin/stat`) is used for device/inode on macOS, Linux and listed BSDs; unsupported hosts, missing `stat`, stat errors and unavailable inode identities fail closed. Only macOS was exercised here.
- `verify-input` and `recheck-input`: the first reads an approval once, validates the receipt schema and exact supplied revision/version, retains its bytes and checks the output; the second rereads the same receipt path, requires identical bytes, and rechecks the still-fresh output. Both are read-only.

The approval object requires `source_revision`, `version`, a nonempty unique list of full lowercase `accepted_commits`, `accepted_by`, and `acceptance_reference`. These are **operator-supplied assertions**, not a signature or proof that the checkout/commits were actually accepted. The missing Git validation and committed workspace-version binding are explicitly future work. The path returned by this preflight is not a reservation: a later staging implementation must use exclusive creation, repeat its checks, and keep inputs/output under trusted control. These checks do **not** guarantee safety against concurrent adversarial filesystem mutation or an untrusted system `stat`/loader environment, and do not detect a bind-mount alias of a nested registry subtree whose mounted root hides the registry ancestor. Symlinks pointing to a safe outside parent are allowed; symlinks into the registry are refused. Paths containing `..` are rejected rather than lexically normalized across symlinks.

## Invoke the slice

Run only on actual, independently supplied inputs; placeholder values are not an approval:

```sh
nu scripts/registry/receipt.nu \
  --receipt /absolute/path/to/approval.json \
  --registry /absolute/path/to/existing/registry \
  --output /absolute/path/to/new-output \
  --revision '<40 lowercase hex digits>' \
  --version '<candidate version>'
```

A successful message says **receipt and fresh-output preflight only**. It must not be reported as a successful package, release-candidate, native-window, GPU, or public-registry verification.

## Source-only evidence

Based on the locally available `origin/main` object `67be53f52dbfcccb71c111d7f22dc21b87ba540e`; the older unmerged `164ae10` scratch was consulted only as behavioral reference. On Nu 0.116.1/macOS, `nu scripts/tests/test_registry_receipt.nu` passed 20 fixtures. These include real case-insensitive filesystem and symlink aliases, invalid UTF-8, nested/escaped duplicate keys, exact-byte receipt changes, schema failures and the standalone CLI. Fixture files are synthetic; no candidate packages or Cargo were run. Eleven selected source mutations were caught: ten by assertions and one by a test error; no survivors or timeouts in that selected set. This is not exhaustive mutation coverage. The Linux/BSD `stat` branches, unsupported-host behavior on Windows, concurrent mutation, and the rest of the registry port have not been independently exercised.

Ubuntu CI at `55f6369` failed five positive fixtures because `sys host.name` reported `Ubuntu`, not `Linux`. The follow-up selects stat arguments using `$nu.os-info.name`; its argument mapping and unknown-host rejection have lightweight fixture coverage, but the changed Linux branch still requires a real Linux CI run. The existing macOS case-alias and symlink fixtures now also require the specific ancestry-rejection reason, so an unrelated host-detection error cannot make them pass.

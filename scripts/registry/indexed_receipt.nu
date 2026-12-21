#!/usr/bin/env nu
# Binds a self-reported first-prefix receipt and unexecuted job plan to an
# already validated index snapshot. No staging, process execution or writes.
use receipt.nu [strict-json]
use index_identity.nu [index-path recheck-index]
use consumer_receipt.nu [check-receipt recheck-receipt]
use ../project.nu [PUBLISH]

# Domain-separated, order-independent SHA-256 over exact indexed file bytes.
# Paths in a validated index are ASCII and cannot contain colon/newline. Hashes
# are practical fingerprints, not signatures or independent attestations.
export def snapshot-fingerprint [snapshot: list] {
    if ($snapshot | is-empty) { error make {msg: 'empty index snapshot'} }
    let files = ($snapshot | sort-by path)
    mut seen = []
    mut lines = []
    for file in $files {
        if (($file | columns | sort) != ['bytes' 'path']) or ($file.path | describe) != 'string' or not ($file.path =~ '^[a-z0-9._/-]+$') or (($file.path | split row '/') | any {|p| $p in ['' '.' '..'] }) or $file.path in $seen or ($file.bytes | describe) != 'binary' {
            error make {msg: 'invalid or duplicate index snapshot entry'}
        }
        $seen = ($seen | append $file.path)
        $lines = ($lines | append $'($file.path | str length):($file.path):($file.bytes | hash sha256)')
    }
    $"fusuma-index-snapshot-v1\n($lines | str join (char nl))\n" | hash sha256
}

# Pure planning primitive only: never treats the supplied snapshot as validated
# and does not resolve semver. Caller must run validated-prefix-jobs instead.
export def draft-prefix-jobs [snapshot: list, version: string] {
    mut jobs = []
    for item in ($PUBLISH | enumerate) {
        let path = (index-path $item.item)
        let entries = ($snapshot | where path == $path)
        if ($entries | length) != 1 { error make {msg: $'missing/duplicate candidate index file: ($item.item)'} }
        let text = ($entries.0.bytes | decode utf-8)
        if ($text | into binary) != $entries.0.bytes { error make {msg: 'invalid index UTF-8'} }
        let rows = ($text | lines | where {|line| not ($line | str trim | is-empty) })
        if ($rows | length) != 1 { error make {msg: 'candidate index must contain exactly one row'} }
        let row = (strict-json ($rows.0 | into binary)).value
        if ($row | get -o name) != $item.item or ($row | get -o vers) != $version { error make {msg: 'candidate index name/version mismatch'} }
        let deps = ($row | get -o deps)
        let t = ($deps | describe)
        if not (($t | str starts-with 'list<') or ($t | str starts-with 'table<')) { error make {msg: 'candidate index dependency list is missing'} }
        mut constraints = []
        for dep in $deps {
            let alias = ($dep | get -o name)
            let given = ($dep | get -o package)
            let package = if $given == null { $alias } else { $given }
            let req = ($dep | get -o req)
            let kind = if ($dep | get -o kind) == null { 'normal' } else { $dep.kind }
            let target = ($dep | get -o target)
            let registry = ($dep | get -o registry)
            let features = ($dep | get -o features)
            if ($alias | describe) != 'string' or not ($alias =~ '^[A-Za-z0-9_-]+$') or ($package | describe) != 'string' or not ($package =~ '^[A-Za-z0-9_-]+$') or ($req | describe) != 'string' or ($req | is-empty) or ($req | str length) > 256 or ($req =~ '[\r\n\x00]') or $kind not-in ['normal' 'dev' 'build'] or ($target != null and ($target | describe) != 'string') or ($registry != null and $registry != 'https://github.com/rust-lang/crates.io-index') or (($dep | get -o optional | describe) != 'bool') or (($dep | get -o default_features | describe) != 'bool') or not (($features | describe) | str starts-with 'list<') or ($features | any {|x| ($x | describe) != 'string' }) {
                error make {msg: $'malformed or unsupported dependency in ($item.item)'}
            }
            let canonical = ($package | str lowercase)
            if $canonical in $PUBLISH {
                let earlier = ($PUBLISH | first $item.index)
                if $package != $canonical or $canonical not-in $earlier { error make {msg: $'candidate dependency is not earlier than ($item.item): ($package)'} }
                $constraints = ($constraints | append {alias: $alias, package: $package, req: $req, kind: $kind, optional: $dep.optional, default_features: $dep.default_features, features: $features, target: $target})
            }
        }
        $jobs = ($jobs | append {ordinal: ($item.index + 1), added: $item.item, crates: ($PUBLISH | first ($item.index + 1)), exact_version: $version, constraints: $constraints, status: 'not-run'})
    }
    $jobs
}

# Recheck both before and after the pure plan; this is not an execution runner.
export def validated-prefix-jobs [indexed: record] {
    recheck-index $indexed | ignore
    let jobs = (draft-prefix-jobs $indexed.snapshot $indexed.archives.manifest.value.version)
    recheck-index $indexed | ignore
    {index_sha256: (snapshot-fingerprint $indexed.snapshot), jobs: $jobs, outcome: 'not-run'}
}

# Enforce that the expected receipt policy refers to this exact verified
# checkout/archive/index. Receipt and tool/offline assertions remain untrusted.
def check-policy [indexed: record, expected: record] {
    let approval = (strict-json $indexed.archives.attribution.input.receipt.bytes).value
    let manifest = (strict-json $indexed.archives.manifest.bytes).value
    let registry = ($indexed.archives.attribution.input.registry | path expand --strict)
    if $expected.revision != $approval.source_revision or $expected.revision != $manifest.source_revision or $expected.version != $approval.version or $expected.version != $manifest.version or $expected.archive_sha256 != $manifest.packages.tsubo or $expected.index_sha256 != (snapshot-fingerprint $indexed.snapshot) or $expected.registry != $registry {
        error make {msg: 'receipt policy differs from validated checkout/archive/index'}
    }
}

export def check-indexed-receipt [indexed: record, evidence: record, expected: record] {
    check-policy $indexed $expected
    recheck-index $indexed | ignore
    let checked = (check-receipt $evidence $expected)
    recheck-index $indexed | ignore
    check-policy $indexed $expected
    {index: $indexed, receipt: $checked}
}

export def recheck-indexed-receipt [checked: record, evidence: record] {
    recheck-index $checked.index | ignore
    check-policy $checked.index $checked.receipt.expected
    recheck-receipt $checked.receipt $evidence | ignore
    recheck-index $checked.index | ignore
    check-policy $checked.index $checked.receipt.expected
    $checked
}

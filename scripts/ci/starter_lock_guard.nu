#!/usr/bin/env nu
# Offline consistency check for the unmodified generated starter manifest and a
# caller-approved package inventory. No Cargo invocation or registry attestation.
use ../project.nu [PUBLISH]
use ../registry/receipt.nu [strict-json]
const REGISTRY = 'registry+https://github.com/rust-lang/crates.io-index'

def toml-bytes [bytes: binary] {
    if ($bytes | bytes length) > 8388608 { error make {msg: 'oversized TOML'} }
    let text = ($bytes | decode utf-8)
    if ($text | into binary) != $bytes { error make {msg: 'invalid UTF-8'} }
    $text | from toml
}

def project-package [name: any] {
    if ($name | describe) != 'string' { return false }
    let normalized = ($name | str lowercase | str replace --all '_' '-')
    $normalized in $PUBLISH or ($normalized | str starts-with 'fusuma-') or $normalized == 'fusuma'
}

# This deliberately accepts only the scaffold's original shape. Adapted apps
# need a separate audit; rejecting extensions here does not make them unsafe.
export def check-starter-lock [version: string, allowed: list, manifest_bytes: binary, lock_bytes: binary] {
    if not ($version =~ '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$') { error make {msg: 'expected stable exact version'} }
    let manifest = (toml-bytes $manifest_bytes)
    if (($manifest | columns | sort) != [dependencies package workspace]) { error make {msg: 'not an unmodified starter manifest'} }
    if $manifest.workspace != {} { error make {msg: 'unexpected workspace settings'} }
    let pkg = $manifest.package
    if (($pkg | columns | sort) != [edition name rust-version version]) or $pkg.version != '0.1.0' or $pkg.edition != '2024' or $pkg.rust-version != '1.90' or not ($pkg.name =~ '^[a-z][a-z0-9]*(-[a-z0-9]+)*$') { error make {msg: 'unexpected starter package'} }
    if (project-package $pkg.name) { error make {msg: 'starter package overlaps Fusuma inventory'} }
    let deps = $manifest.dependencies
    let pinned = $'=($version)'
    if (($deps | columns | sort) != [fusuma fusuma-platform-desktop]) or $deps.fusuma != $pinned or $deps.fusuma-platform-desktop != $pinned { error make {msg: 'starter dependencies must be exact registry pins'} }
    if ($allowed | is-empty) { error make {msg: 'empty approved inventory'} }
    for p in $allowed {
        if (($p | columns | sort) != [checksum name version]) or $p.name not-in $PUBLISH or $p.version != $version or not ($p.checksum =~ '^[0-9a-f]{64}$') { error make {msg: 'invalid approved package'} }
    }
    let names = ($allowed | get name)
    if ($names | uniq | length) != ($names | length) or 'fusuma' not-in $names or 'fusuma-platform-desktop' not-in $names { error make {msg: 'missing or duplicate approved package'} }
    let lock = (toml-bytes $lock_bytes)
    if ($lock.version? | default 0) != 4 or (($lock.package? | describe -d | get type) != 'list') { error make {msg: 'unsupported lockfile'} }
    let roots = ($lock.package | where {|p| ($p.name? | default '') == $pkg.name })
    if ($roots | length) != 1 or ($roots.0.version? | default '') != $pkg.version or ($roots.0.source? | default '') != '' or ($roots.0.checksum? | default '') != '' { error make {msg: 'starter lock root mismatch'} }
    let locked = ($lock.package | where {|p| project-package ($p.name? | default '') })
    if ($locked | length) != ($allowed | length) { error make {msg: 'Fusuma lock inventory differs'} }
    for p in $allowed {
        let found = ($locked | where {|item| ($item.name? | default '') == $p.name })
        if ($found | length) != 1 { error make {msg: 'missing or duplicate lock package'} }
        let row = $found.0
        if ($row.version? | default '') != $version or ($row.source? | default '') != $REGISTRY or ($row.checksum? | default '') != $p.checksum { error make {msg: 'lock package version, source or checksum mismatch'} }
    }
    {outcome: 'starter-manifest-lock-consistency-only', version: $version, package: $pkg.name, packages: ($allowed | sort-by name), manifest_sha256: ($manifest_bytes | hash sha256), lock_sha256: ($lock_bytes | hash sha256)}
}

def main [spec: path] {
    let data = (open --raw $spec | into binary)
    if ($data | bytes length) > 1048576 { error make {msg: 'oversized spec'} }
    let s = (strict-json $data).value
    if (($s | columns | sort) != [allowed lock manifest version]) { error make {msg: 'unexpected spec fields'} }
    check-starter-lock $s.version $s.allowed (open --raw $s.manifest | into binary) (open --raw $s.lock | into binary) | to json --indent 2
}

#!/usr/bin/env nu
# Read-only third-party inventory. No Cargo, writes, archive extraction or staging.
use receipt.nu [strict-json]
use index_identity.nu [index-path recheck-index]
use indexed_receipt.nu [snapshot-fingerprint]
use ../project.nu [PUBLISH]

const CRATES_IO = 'registry+https://github.com/rust-lang/crates.io-index'
const INDEX_URL = 'https://github.com/rust-lang/crates.io-index'

def valid-name [name: any] {
    ($name | describe) == 'string' and ($name =~ '^[A-Za-z0-9_-]+$') and ($name | str length) <= 128
}

def valid-version [version: any] {
    ($version | describe) == 'string' and ($version =~ '^[0-9][0-9A-Za-z.+-]*$') and ($version | str length) <= 128
}

def deps-of [row: record] {
    let deps = ($row | get -o deps)
    let typ = ($deps | describe)
    if not (($typ | str starts-with 'list<') or ($typ | str starts-with 'table<')) { error make {msg: 'index dependency list missing'} }
    for dep in $deps {
        let alias = ($dep | get -o name)
        let renamed = ($dep | get -o package)
        let package = if $renamed == null { $alias } else { $renamed }
        let req = ($dep | get -o req)
        let kind = ($dep | get -o kind)
        let target = ($dep | get -o target)
        let registry = ($dep | get -o registry)
        let features = ($dep | get -o features)
        if not (valid-name $alias) or not (valid-name $package) or ($req | describe) != 'string' or ($req | is-empty) or ($req | str length) > 256 or ($req =~ '[\r\n\x00]') or $kind not-in [null 'normal' 'dev' 'build'] or ($target != null and ($target | describe) != 'string') or ($registry != null and $registry != $INDEX_URL) or (($dep | get -o optional | describe) != 'bool') or (($dep | get -o default_features | describe) != 'bool') or not (($features | describe) | str starts-with 'list<') or ($features | any {|x| ($x | describe) != 'string' }) {
            error make {msg: 'invalid or unsupported index dependency metadata'}
        }
    }
    $deps
}

# Pure with respect to the supplied snapshot and lock; reads only the separate
# archive directory. It does NOT validate the snapshot/lock source or archives
# as tar files; callers needing bound evidence must use verify-third-party.
export def inspect-third-party [snapshot: list, lock_bytes: binary, directory: path] {
    snapshot-fingerprint $snapshot | ignore
    let text = ($lock_bytes | decode utf-8)
    if ($text | into binary) != $lock_bytes { error make {msg: 'invalid lock UTF-8'} }
    let lock = ($text | from toml)
    if ($lock | get -o version) not-in [3 4] { error make {msg: 'unsupported lock version'} }
    let packages = ($lock | get -o package)
    let typ = ($packages | describe)
    if not (($typ | str starts-with 'list<') or ($typ | str starts-with 'table<')) { error make {msg: 'lock package list missing'} }
    mut seen = []
    mut third = []
    for p in $packages {
        let name = ($p | get -o name)
        let version = ($p | get -o version)
        let source = ($p | get -o source)
        if not (valid-name $name) or not (valid-version $version) { error make {msg: 'invalid lock package identity'} }
        let key = $'($name)@($version)'
        if $key in $seen { error make {msg: 'duplicate lock package identity'} }
        $seen = ($seen | append $key)
        if $source != null {
            if $source != $CRATES_IO or ($name | str lowercase) in $PUBLISH { error make {msg: 'unsupported lock source or candidate registry entry'} }
            let digest = ($p | get -o checksum)
            if ($digest | describe) != 'string' or not ($digest =~ '^[0-9a-f]{64}$') { error make {msg: 'invalid lock checksum'} }
            $third = ($third | append $p)
        }
    }
    let root = (ls --all --directory $directory | first)
    if $root.type != 'dir' { error make {msg: 'third-party archive root must be a non-symlink directory'} }
    let entries = (ls --all $directory)
    let expected = ($third | each {|p| $'($p.name)-($p.version).crate'} | sort)
    if ($expected | uniq | length) != ($expected | length) or ($entries | each {|e| $e.name | path basename } | sort) != $expected or ($entries | any {|e| $e.type != 'file' }) {
        error make {msg: 'third-party archive set is not exact regular files'}
    }
    mut rows = []
    for file in $snapshot {
        if $file.path == 'config.json' { continue }
        let text = ($file.bytes | decode utf-8)
        if ($text | into binary) != $file.bytes { error make {msg: 'invalid index UTF-8'} }
        for line in ($text | lines) {
            if ($line | str trim | is-empty) { error make {msg: 'blank index row'} }
            let row = (strict-json ($line | into binary)).value
            let name = ($row | get -o name)
            let version = ($row | get -o vers)
            if not (valid-name $name) or not (valid-version $version) or (index-path $name) != $file.path { error make {msg: 'invalid index identity'} }
            if ($name | str lowercase) not-in $PUBLISH { $rows = ($rows | append $row) }
        }
    }
    if ($rows | length) != ($third | length) { error make {msg: 'third-party index and lock counts differ'} }
    mut checked = []
    for p in $third {
        let matching = ($rows | where {|r| $r.name == $p.name and $r.vers == $p.version })
        if ($matching | length) != 1 { error make {msg: 'third-party index identity missing or duplicated'} }
        let row = $matching.0
        if ($row | get -o cksum) != $p.checksum { error make {msg: 'third-party index and lock checksums differ'} }
        if 'yanked' in ($row | columns) and ($row.yanked | describe) != 'bool' { error make {msg: 'invalid yanked field'} }
        let deps = (deps-of $row)
        let resolved = if ($p | get -o dependencies) == null { [] } else { $p.dependencies }
        if not (($resolved | describe) | str starts-with 'list<') or ($resolved | uniq | length) != ($resolved | length) { error make {msg: 'invalid lock dependency list'} }
        for ref in $resolved {
            if ($ref | describe) != 'string' or not ($ref =~ '^[A-Za-z0-9_-]+( [0-9][0-9A-Za-z.+-]*)?$') { error make {msg: 'unsupported lock dependency reference'} }
            let parts = ($ref | split row ' ')
            let matches = ($packages | where {|q| $q.name == $parts.0 and (($parts | length) == 1 or $q.version == $parts.1) })
            if ($matches | length) != 1 { error make {msg: 'lock dependency reference is missing or ambiguous'} }
            let declared = ($deps | where {|d| (if ($d | get -o package) == null { $d.name } else { $d.package }) == $parts.0 })
            if ($declared | is-empty) { error make {msg: 'resolved lock dependency is absent from index metadata'} }
        }
        let path = ($directory | path join $'($p.name)-($p.version).crate')
        if (open --raw $path | hash sha256) != $p.checksum { error make {msg: 'third-party archive checksum mismatch'} }
        $checked = ($checked | append {name: $p.name, version: $p.version, checksum: $p.checksum, deps: $deps, lock_dependencies: $resolved})
    }
    $checked | sort-by name version
}

#!/usr/bin/env nu
# Synthetic archive bytes and index/lock metadata only; no Cargo or staging.
use std/assert
use runner.nu *
use ../registry/index_identity.nu [index-path verify-index]
use ../registry/third_party.nu [inspect-third-party]
use ../registry/third_party_adapter.nu [verify-third-party recheck-third-party]
use ../project.nu [PUBLISH]
use test_registry_archive.nu

def rejected [body: closure] { try { do $body | ignore; false } catch { true } }

def fixture [] {
    let root = $'/tmp/sumie/registry-third-party-fixture-(random uuid)'
    mkdir $root
    let depbytes = ('archive-dep' | into binary)
    let leafbytes = ('archive-leaf' | into binary)
    $depbytes | save --raw ($root | path join 'dep-1.0.0.crate')
    $leafbytes | save --raw ($root | path join 'leaf-2.0.0.crate')
    let dep = ($depbytes | hash sha256)
    let leaf = ($leafbytes | hash sha256)
    let lock = $'version = 4
[[package]]
name = "dep"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "($dep)"
dependencies = ["leaf 2.0.0"]
[[package]]
name = "leaf"
version = "2.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "($leaf)"
'
    let edge = {name: 'renamed_leaf', package: 'leaf', req: '^2', kind: 'normal', optional: false, default_features: true, features: [], target: null, registry: null}
    let rows = [
        {name: 'dep', vers: '1.0.0', cksum: $dep, deps: [$edge], yanked: false}
        {name: 'leaf', vers: '2.0.0', cksum: $leaf, deps: [], yanked: false}
    ]
    let snapshot = ($rows | each {|row| {path: (index-path $row.name), bytes: ($row | to json --raw | into binary)} })
    {root: $root, lock: ($lock | into binary), snapshot: $snapshot}
}

def 'test third party: index lock archives agree and retain renamed edge' [] {
    let f = (fixture)
    let got = (inspect-third-party $f.snapshot $f.lock $f.root)
    assert equal ($got | length) 2
    assert equal $got.0.name 'dep'
    assert equal $got.0.deps.0.package 'leaf'
    assert equal $got.0.lock_dependencies ['leaf 2.0.0']
    let without_yank = ($f.snapshot.0.bytes | decode utf-8 | from json | reject yanked | to json --raw | into binary)
    let snapshot = ($f.snapshot | update 0.bytes $without_yank)
    let lock = ($f.lock | decode utf-8 | str replace 'leaf 2.0.0' 'leaf' | into binary)
    assert equal ((inspect-third-party $snapshot $lock $f.root) | length) 2
}

def 'test third party: extra missing changed or symlink archives fail' [] {
    for issue in ['extra' 'missing' 'changed' 'symlink'] {
        let f = (fixture)
        let path = ($f.root | path join 'leaf-2.0.0.crate')
        if $issue == 'extra' { 'bad' | save --raw ($f.root | path join 'other.crate') }
        if $issue == 'missing' { mv $path $'($f.root)-outside' }
        if $issue == 'changed' { 'bad' | save --raw --force $path }
        if $issue == 'symlink' { let dest = $'($f.root)-outside'; mv $path $dest; ^ln -s $dest $path }
        assert (rejected { inspect-third-party $f.snapshot $f.lock $f.root })
    }
}

def 'test third party: lock source checksum and resolved edges align with index' [] {
    let f = (fixture)
    let badlocks = [
        ($f.lock | decode utf-8 | str replace 'registry+https://github.com/rust-lang/crates.io-index' 'git+https://example.invalid' | into binary)
        ($f.lock | decode utf-8 | str replace 'leaf 2.0.0' 'missing 2.0.0' | into binary)
        ($f.lock | decode utf-8 | str replace 'leaf 2.0.0' 'leaf 3.0.0' | into binary)
        ($f.lock | decode utf-8 | str replace 'checksum = "' 'checksum = "0' | into binary)
    ]
    for lock in $badlocks { assert (rejected { inspect-third-party $f.snapshot $lock $f.root }) }
    let row = ($f.snapshot.0.bytes | decode utf-8 | from json | update deps [])
    let badindex = ($f.snapshot | update 0.bytes ($row | to json --raw | into binary))
    assert (rejected { inspect-third-party $badindex $f.lock $f.root })
    let row = ($f.snapshot.0.bytes | decode utf-8 | from json | update cksum ('0' | fill -w 64 -c '0'))
    let badindex = ($f.snapshot | update 0.bytes ($row | to json --raw | into binary))
    assert (rejected { inspect-third-party $badindex $f.lock $f.root })
    let row = ($f.snapshot.0.bytes | decode utf-8 | from json | update yanked null)
    let badindex = ($f.snapshot | update 0.bytes ($row | to json --raw | into binary))
    assert (rejected { inspect-third-party $badindex $f.lock $f.root })
    assert (rejected { inspect-third-party ($f.snapshot | drop) $f.lock $f.root })
    assert (rejected { inspect-third-party ($f.snapshot | append $f.snapshot.0) $f.lock $f.root })
}

def 'test third party: bound adapter rechecks index archive inventory and candidate invariant' [] {
    let t = (fixture)
    let f = (test_registry_archive fixture ($t.lock | decode utf-8))
    let archive = (test_registry_archive check $f)
    let index = ($f.registry | path join 'index')
    mkdir $index
    for name in $PUBLISH {
        let file = ($index | path join (index-path $name))
        mkdir ($file | path dirname)
        {name: $name, vers: '1.2.3', cksum: ($archive.manifest.value.packages | get $name), yanked: false, deps: []} | to json --raw | save --raw $file
    }
    for file in $t.snapshot {
        let path = ($index | path join $file.path)
        mkdir ($path | path dirname)
        $file.bytes | save --raw $path
    }
    let indexed = (verify-index $archive)
    let result = (verify-third-party $indexed $t.root)
    assert equal $result.outcome 'inventory-only'
    assert equal ($result.inventory | length) 2
    assert equal $result.lock_bytes $t.lock
    let file = ($t.root | path join 'leaf-2.0.0.crate')
    'tampered' | save --force --raw $file
    assert (rejected { recheck-third-party $result })
    'archive-leaf' | save --force --raw $file
    let forged = ($indexed | update snapshot ($indexed.snapshot | reverse | drop))
    assert (rejected { verify-third-party $forged $t.root })
    let index_file = ($index | path join (index-path 'dep'))
    let original = (open --raw $index_file)
    ' ' | save --append --raw $index_file
    assert (rejected { recheck-third-party $result })
    $original | save --force --raw $index_file
    let lock_file = ($f.repo | path join 'Cargo.lock')
    '# changed' | save --append --raw $lock_file
    assert (rejected { recheck-third-party $result })
    $t.lock | save --force --raw $lock_file
    # A third-party file in the candidate directory must still violate the
    # original exactly-21 invariant, even when the separate inventory is valid.
    'extra' | save --raw ($f.registry | path join 'other-1.0.0.crate')
    assert (rejected { recheck-third-party $result })
}

def main [] { run-tests }

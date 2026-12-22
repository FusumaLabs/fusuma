#!/usr/bin/env nu
# Synthetic planning checks only: no registry is materialized and Cargo is not run.
use std/assert
use runner.nu *
use ../project.nu [PUBLISH]
use ../registry/index_identity.nu [index-path]
use ../registry/materialization_plan.nu [draft-plan verified-plan]
use ../registry/index_identity.nu [verify-index]
use ../registry/third_party_adapter.nu [verify-third-party]
use ../registry/archive_contents.nu [verify-archive-contents]
use test_registry_archive.nu

def fixture [] {
    let candidates = ($PUBLISH | each {|name| {name: $name, version: '1.2.3', checksum: ('a' | fill -w 64 -c 'a'), source: $'/source/($name)-1.2.3.crate'} })
    let third = [{name: serde, version: '1.0.0', checksum: ('b' | fill -w 64 -c 'b'), source: '/third/serde-1.0.0.crate'} {name: serde, version: '2.0.0', checksum: ('c' | fill -w 64 -c 'c'), source: '/third/serde-2.0.0.crate'}]
    let files = ($candidates | each {|p| {path: (index-path $p.name), bytes: ({name: $p.name, vers: $p.version, cksum: $p.checksum, deps: [], features: {}, yanked: false} | to json --raw | into binary)} })
    let rows = ($third | each {|p| {name: $p.name, vers: $p.version, cksum: $p.checksum, deps: [], features: {}, yanked: false} | to json --raw } | str join (char nl) | into binary)
    {snapshot: ($files | append {path: (index-path serde), bytes: $rows} | append {path: config.json, bytes: ('{"dl":"https://invalid.example"}' | into binary)}), candidates: $candidates, third: $third}
}

def 'test materialization plan: all prefixes include exactly approved candidates and third party' [] {
    let f = (fixture)
    for ordinal in 1..($PUBLISH | length) {
        let plan = (draft-plan $f.snapshot $f.candidates $f.third $ordinal)
        assert equal $plan.outcome 'unexecuted-plan-only'
        assert equal $plan.candidates ($PUBLISH | first $ordinal)
        assert equal ($plan.archives | length) ($ordinal + 2)
        assert equal ($plan.index | length) ($ordinal + 2)
        assert ('serde-1.0.0.crate' in $plan.archives.destination)
        assert ('serde-2.0.0.crate' in $plan.archives.destination)
        assert equal (($plan.index | where destination == 'index/config.json' | first).bytes) (($f.snapshot | where path == config.json | first).bytes)
        if $ordinal < ($PUBLISH | length) { assert (($PUBLISH | get $ordinal | $in + '-1.2.3.crate') not-in $plan.archives.destination) }
    }
}

def 'test materialization plan: missing mismatched and aliased data fails' [] {
    let f = (fixture)
    assert error {|| draft-plan ($f.snapshot | drop) $f.candidates $f.third 1 }
    assert error {|| draft-plan $f.snapshot ($f.candidates | drop) $f.third 1 }
    assert error {|| draft-plan $f.snapshot $f.candidates ($f.third | first 1) 1 }
    assert error {|| draft-plan $f.snapshot ($f.candidates | update 0.checksum ('d' | fill -w 64 -c 'd')) $f.third 1 }
    assert error {|| draft-plan $f.snapshot ($f.candidates | update 0.version '9.9.9') $f.third 1 }
    assert error {|| draft-plan $f.snapshot $f.candidates ($f.third | update 1.source ($f.third | get 0.source)) 1 }
    assert error {|| draft-plan $f.snapshot $f.candidates ($f.third | append ($f.third | first)) 1 }
    assert error {|| draft-plan $f.snapshot $f.candidates ($f.third | append {name: TSUBO, version: '1.2.3', checksum: ('a' | fill -w 64 -c 'a'), source: '/third/alias.crate'}) 1 }
    assert error {|| draft-plan $f.snapshot $f.candidates $f.third 0 }
    assert error {|| draft-plan $f.snapshot $f.candidates $f.third 22 }
}

def 'test materialization plan: bad paths duplicate rows and bytes fail' [] {
    let f = (fixture)
    assert error {|| draft-plan ($f.snapshot | update 0.path '../escape') $f.candidates $f.third 1 }
    assert error {|| draft-plan ($f.snapshot | append ($f.snapshot | first)) $f.candidates $f.third 1 }
    assert error {|| draft-plan ($f.snapshot | update 0.bytes 0x[ff]) $f.candidates $f.third 1 }
    assert error {|| draft-plan ($f.snapshot | update 0.bytes ('{"name":"tsubo","name":"other"}' | into binary)) $f.candidates $f.third 1 }
    assert error {|| draft-plan $f.snapshot ($f.candidates | update 0.version '../escape') $f.third 1 }
}

# End-to-end synthetic receipts are rechecked: not an actual Cargo registry.
def 'test materialization plan: bound synthetic content detects later changes' [] {
    let root = $'/tmp/sumie/registry-plan-test-(random uuid)'
    let build = ($root | path join build)
    let third = ($root | path join third)
    mkdir ($build | path join 'leaf-2.0.0') $third
    '[package]
name = "leaf"
version = "2.0.0"
' | save --raw ($build | path join 'leaf-2.0.0' 'Cargo.toml')
    let leaf = ($third | path join 'leaf-2.0.0.crate')
    let packed = (do { ^tar -C $build -czf $leaf 'leaf-2.0.0' } | complete)
    assert equal $packed.exit_code 0
    let checksum = (open --raw $leaf | hash sha256)
    let lock = $'version = 4
[[package]]
name = "leaf"
version = "2.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "($checksum)"
'
    let f = (test_registry_archive fixture $lock)
    let archive = (test_registry_archive check $f)
    let index = ($f.registry | path join 'index')
    mkdir $index
    '{"dl":"https://invalid.example"}' | save --raw ($index | path join config.json)
    for name in $PUBLISH {
        let path = ($index | path join (index-path $name))
        mkdir ($path | path dirname)
        {name: $name, vers: '1.2.3', cksum: ($archive.manifest.value.packages | get $name), yanked: false, deps: []} | to json --raw | save --raw $path
    }
    let index_leaf = ($index | path join (index-path leaf))
    mkdir ($index_leaf | path dirname)
    {name: leaf, vers: '2.0.0', cksum: $checksum, yanked: false, deps: []} | to json --raw | save --raw $index_leaf
    let content = (verify-archive-contents (verify-third-party (verify-index $archive) $third))
    let plan = (verified-plan $content 1)
    assert equal $plan.outcome 'unexecuted-plan-only'
    assert equal ($plan.archives | length) 2
    assert (not ($f.output | path exists -n))
    'changed' | save --force --raw $leaf
    assert error {|| verified-plan $content 1 }
    rm -r $root $f.root
}

def main [] { run-tests }

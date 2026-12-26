#!/usr/bin/env nu
# Entirely synthetic tiny archives; no Cargo or registry server.
use std/assert
use runner.nu *
use ../project.nu [PUBLISH]
use ../registry/index_identity.nu [index-path verify-index]
use ../registry/third_party_adapter.nu [verify-third-party]
use ../registry/archive_contents.nu [verify-archive-contents]
use ../registry/materialize_local.nu [materialize recheck-view]
use test_registry_archive.nu

def fixture [] {
    let root = (('/tmp/sumie' | path expand --strict) | path join $'materialize-test-(random uuid)')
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
    let index = ($f.registry | path join index)
    mkdir $index
    '{"dl":"https://invalid.example"}' | save --raw ($index | path join config.json)
    for name in $PUBLISH {
        let path = ($index | path join (index-path $name))
        mkdir ($path | path dirname)
        {name: $name, vers: '1.2.3', cksum: ($archive.manifest.value.packages | get $name), yanked: false, deps: []} | to json --raw | save --raw $path
    }
    let path = ($index | path join (index-path leaf))
    mkdir ($path | path dirname)
    {name: leaf, vers: '2.0.0', cksum: $checksum, yanked: false, deps: []} | to json --raw | save --raw $path
    {root: $root, archive_root: $f.root, leaf: $leaf, content: (verify-archive-contents (verify-third-party (verify-index $archive) $third))}
}

def 'test materialize: bound inputs yield read-back local view only' [] {
    let f = (fixture)
    let target = ($f.root | path join view)
    let receipt = (materialize $f.content 1 $target)
    assert equal $receipt.outcome 'local-view-readback-only'
    assert equal ($receipt.files | length) 5
    assert (($target | path join 'index' 'config.json') | path exists)
    for entry in $receipt.files { assert equal (open --raw ($target | path join $entry.path) | hash sha256) $entry.sha256 }
    assert equal (recheck-view $f.content $receipt) $receipt
    # Changes after materialization must be detected before this view is used.
    let leaf = (open --raw $f.leaf | into binary)
    'changed archive' | save --raw --force $f.leaf
    assert error {|| recheck-view $f.content $receipt }
    $leaf | save --raw --force $f.leaf
    let source = $f.content.inventory.index.archives.attribution.source
    let lock = ($source | path join Cargo.lock)
    let lock_bytes = (open --raw $lock | into binary)
    'changed source' | save --raw --force $lock
    assert error {|| recheck-view $f.content $receipt }
    $lock_bytes | save --raw --force $lock
    let index = ($f.content.inventory.index.archives.attribution.input.registry | path join index (index-path $PUBLISH.0))
    let index_bytes = (open --raw $index | into binary)
    'changed index' | save --raw --force $index
    assert error {|| recheck-view $f.content $receipt }
    $index_bytes | save --raw --force $index
    assert error {|| recheck-view $f.content ($receipt | update original_index_sha256 ('0' | fill -w 64 -c '0')) }
    let extra = ($target | path join '.unexpected')
    'extra' | save --raw $extra
    assert error {|| recheck-view $f.content $receipt }
    rm $extra
    let file = ($target | path join 'index' 'config.json')
    let old = (open --raw $file | into binary)
    'changed' | save --raw --force $file
    assert error {|| recheck-view $f.content $receipt }
    $old | save --raw --force $file
    rm $file
    assert error {|| recheck-view $f.content $receipt }
    assert error {|| materialize $f.content 1 $target }
    rm -r $f.root $f.archive_root
}

def 'test materialize: refuses existing and linked destinations and changed source' [] {
    let f = (fixture)
    let dir = ($f.root | path join existing)
    mkdir $dir
    assert error {|| materialize $f.content 1 $dir }
    let link = ($f.root | path join link)
    assert equal (do { ^ln -s $dir $link } | complete).exit_code 0
    assert error {|| materialize $f.content 1 ($link | path join view) }
    assert error {|| materialize $f.content 1 $link }
    assert error {|| materialize $f.content 1 ($f.root | path join '..' escape) }
    let target = ($f.root | path join changed)
    'bad' | save --raw --force $f.leaf
    assert error {|| materialize $f.content 1 $target }
    assert (not ($target | path exists -n))
    rm -r $f.root $f.archive_root
}

def main [] { run-tests }

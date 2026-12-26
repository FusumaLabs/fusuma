#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../project.nu [PUBLISH]
use ../registry/offline_rehearsal.nu [consumer-manifest registry-config invoke-offline]
use ../registry/prefix_graph.nu [check-prefix-graph]

def tool [name: string] {
    let r = (do { ^rustup which --toolchain 1.90 $name } | complete)
    if $r.exit_code != 0 { error make {msg: 'Rust 1.90 toolchain required for offline fixture'} }
    $r.stdout | str trim
}

def 'test offline rehearsal: exact prefix manifests and isolated config' [] {
    for ordinal in 1..($PUBLISH | length) {
        let manifest = (consumer-manifest $ordinal '0.5.0' | from toml)
        assert equal ($manifest.dependencies | columns | sort) ($PUBLISH | first $ordinal | sort)
        for name in ($PUBLISH | first $ordinal) {
            assert equal ($manifest.dependencies | get $name) {version: '=0.5.0', default-features: false}
        }
        assert equal $manifest.workspace {}
    }
    assert error {|| consumer-manifest 0 '0.5.0' }
    assert error {|| consumer-manifest 22 '0.5.0' }
    assert error {|| consumer-manifest 1 '0.4.0' }
    assert error {|| registry-config '/tmp/bad"path' }
    assert error {|| registry-config '/tmp/../other' }
    let cfg = (registry-config '/private/tmp/view' | from toml)
    assert equal ($cfg.source | get 'crates-io' | get 'replace-with') 'candidate'
    assert equal ($cfg.source.candidate | get 'local-registry') '/private/tmp/view'
    assert equal $cfg.net.offline true
    assert error {|| invoke-offline '/bad/cargo' '/bad/rustc' '/tmp' '/tmp' '/tmp' ['metadata' '--offline'] }
}

# A single tiny synthetic archive, not release packaging or a 21-prefix receipt.
# Executes the same env-isolated 1.90 commands and actual Cargo graph checker.
def real-fixture [] {
    let cargo = (tool cargo)
    let rustc = (tool rustc)
    let temp = (^mktemp -d | str trim)
    let root = (do { cd $temp; ^pwd -P } | str trim)
    let registry = ($root | path join registry)
    let consumer = ($root | path join consumer)
    let home = ($root | path join cargo-home)
    let target = ($root | path join target)
    let build = ($root | path join build)
    mkdir ($build | path join 'tsubo-0.5.0' src) ($registry | path join index ts ub) ($consumer | path join src) ($consumer | path join '.cargo') $home $target
    '[package]
name = "tsubo"
version = "0.5.0"
edition = "2024"
' | save --raw ($build | path join 'tsubo-0.5.0' Cargo.toml)
    'pub fn fixture() {}' | save --raw ($build | path join 'tsubo-0.5.0' src lib.rs)
    let archive = ($registry | path join 'tsubo-0.5.0.crate')
    let tar = (with-env {COPYFILE_DISABLE: '1'} { do { ^tar -C $build -czf $archive 'tsubo-0.5.0' } | complete })
    assert equal $tar.exit_code 0
    let checksum = (open --raw $archive | hash sha256)
    '{"dl":"https://invalid.example"}' | save --raw ($registry | path join index config.json)
    {name: tsubo, vers: '0.5.0', cksum: $checksum, deps: [], features: {}, yanked: false} | to json --raw | save --raw ($registry | path join index ts ub tsubo)
    consumer-manifest 1 '0.5.0' | save --raw ($consumer | path join Cargo.toml)
    registry-config $registry | save --raw ($consumer | path join '.cargo' config.toml)
    "fn main() {}\n" | save --raw ($consumer | path join src main.rs)
    let gen = (invoke-offline $cargo $rustc $consumer $home $target ['generate-lockfile' '--offline'])
    assert equal $gen.exit_code 0 $gen.stderr
    let lock = (open --raw ($consumer | path join Cargo.lock) | into binary)
    let meta = (invoke-offline $cargo $rustc $consumer $home $target ['metadata' '--offline' '--locked' '--format-version' '1'])
    assert equal $meta.exit_code 0 $meta.stderr
    let graph = (check-prefix-graph 1 '0.5.0' [{name: tsubo, version: '0.5.0', checksum: $checksum}] $lock ($meta.stdout | into binary) $consumer $home)
    assert equal $graph.crates [tsubo]
    let bad = ($lock | decode utf-8 | str replace $checksum ('0' | fill -w 64 -c '0') | into binary)
    assert error {|| check-prefix-graph 1 '0.5.0' [{name: tsubo, version: '0.5.0', checksum: $checksum}] $bad ($meta.stdout | into binary) $consumer $home }
    # The second crate is not present in the view, so Cargo must not resolve it.
    consumer-manifest 2 '0.5.0' | save --raw --force ($consumer | path join Cargo.toml)
    let missing = (invoke-offline $cargo $rustc $consumer $home $target ['metadata' '--offline' '--locked' '--format-version' '1'])
    assert ($missing.exit_code != 0)
    rm -r $root
}

def main [] {
    run-tests
    if ($env.FUSUMA_TEST_RUST_190? | default '') == '1' {
        real-fixture
        print 'Real Rust 1.90 offline fixture passed (one synthetic prefix).'
    } else {
        print 'Real Rust 1.90 fixture NOT RUN; set FUSUMA_TEST_RUST_190=1 to require it.'
    }
}

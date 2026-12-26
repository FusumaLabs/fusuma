#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../registry/package_candidates.nu [package-members]
use ../registry/candidate_index_rows.nu [rehearsal-row stage-rows]
use ../registry/archive_contents.nu [compare-dependencies]
use ../registry/index_semantics.nu [compare-published-features]

def 'test Cargo 1.90 generated archives resolve with rehearsal rows' [] {
    let root = ($env.PWD | path join target $'candidate-index-test-(random uuid)')
    let source = ($root | path join source)
    let home = ($root | path join home)
    mkdir ($source | path join a src) ($source | path join b src) $home
    '[workspace]
members = ["a", "b"]
resolver = "2"
' | save --raw ($source | path join Cargo.toml)
    '[package]
name = "unpub-fixture-tomo-a"
version = "0.5.0"
edition = "2021"
links = "tomo_test"
build = "build.rs"
rust-version = "1.70"
[features]
fast = []
' | save --raw ($source | path join a Cargo.toml)
    'fn main() {}' | save --raw ($source | path join a build.rs)
    'pub fn f() {}' | save --raw ($source | path join a src lib.rs)
    '[package]
name = "unpub-fixture-tomo-b"
version = "0.5.0"
edition = "2021"
[features]
switch = ["dep:renamed", "renamed?/fast"]
[target."cfg(unix)".dependencies]
renamed = { package = "unpub-fixture-tomo-a", path = "../a", version = "=0.5.0", optional = true, default-features = false }
' | save --raw ($source | path join b Cargo.toml)
    'pub fn g() {}' | save --raw ($source | path join b src lib.rs)
    let cargo = (^rustup which --toolchain 1.90 cargo | str trim)
    let rustc = (^rustup which --toolchain 1.90 rustc | str trim)
    let lock = (with-env {CARGO_HOME: $home, RUSTC: $rustc, CARGO_NET_OFFLINE: 'true'} { cd $source; do { ^$cargo generate-lockfile --offline } | complete })
    assert equal $lock.exit_code 0
    let names = ['unpub-fixture-tomo-a' 'unpub-fixture-tomo-b']
    let packages = (package-members $source ($root | path join built) $home $names '0.5.0')
    let staged = (stage-rows $packages.directory ($root | path join staged) $names '0.5.0')
    assert equal $staged.outcome 'local-candidate-index-rows-only'
    assert equal ($staged.rows | length) 2
    assert (try { stage-rows $packages.directory ($root | path join staged) $names '0.5.0'; false } catch { true })
    assert (try { stage-rows $packages.directory ($root | path join duplicate) [$names.0 $names.0] '0.5.0'; false } catch { true })
    assert (try { stage-rows $packages.directory ($packages.directory | path join overlap) $names '0.5.0'; false } catch { true })
    assert (try { stage-rows $packages.directory ($root | path join missing) ($names | append 'absent') '0.5.0'; false } catch { true })
    assert (not (($root | path join missing) | path exists -n))
    let registry = ($root | path join registry)
    let index = ($registry | path join index)
    mkdir $index
    '{"dl":"https://invalid.example"}' | save --raw ($index | path join config.json)
    mut generated = []
    for name in $names {
        let archive = ($packages.directory | path join $'($name)-0.5.0.crate')
        let result = ($staged.rows | where {|x| $x.row.name == $name } | first)
        $generated = ($generated | append $result)
        let out = ($index | path join $result.path)
        mkdir ($out | path dirname)
        cp ($staged.directory | path join $result.path) $out
        cp $archive ($registry | path join ($archive | path basename))
    }
    let a = $generated.0.row
    let b = $generated.1.row
    assert equal $a.links 'tomo_test'
    assert equal $a.rust_version '1.70'
    assert equal $b.v 2
    assert equal ($b.features2 | get switch) ['dep:renamed' 'renamed?/fast']
    assert equal $b.deps.0.name 'renamed'
    assert equal $b.deps.0.package $names.0
    assert equal $b.deps.0.target 'cfg(unix)'
    assert equal $b.deps.0.optional true
    assert equal $b.deps.0.default_features false
    # Controls exercise independent comparators, not the row generator itself.
    let manifest = {package: {name: $names.1, version: '0.5.0'}, features: {switch: ['dep:renamed' 'renamed?/fast']}, target: {'cfg(unix)': {dependencies: {renamed: {package: $names.0, version: '=0.5.0', optional: true, 'default-features': false}}}}}
    let changed = ($b.deps | update 0.optional false)
    assert (try { compare-dependencies $manifest $changed; false } catch { true })
    assert (try { compare-published-features $manifest ($b | upsert features2.switch ['dep:renamed']); false } catch { true })
    assert (try { rehearsal-row ($packages.directory | path join $'($names.0)-0.5.0.crate') $names.1 '0.5.0'; false } catch { true })
    let consumer = ($root | path join consumer)
    let cargo_home = ($root | path join consumer-home)
    mkdir ($consumer | path join src) $cargo_home
    '[package]
name = "consumer"
version = "0.1.0"
edition = "2021"
[workspace]
[dependencies]
unpub-fixture-tomo-b = { version = "=0.5.0", features = ["switch"] }
' | save --raw ($consumer | path join Cargo.toml)
    'pub fn x() {}' | save --raw ($consumer | path join src lib.rs)
    $'[source.crates-io]
replace-with = "fixture"
[source.fixture]
local-registry = "($registry)"
' | save --raw ($cargo_home | path join config.toml)
    # A missing dependency from a distinct Cargo home must not be hidden by a
    # cache populated by the successful resolution.
    let missing_home = ($root | path join missing-home)
    mkdir $missing_home
    cp ($cargo_home | path join config.toml) ($missing_home | path join config.toml)
    let missing_index = ($index | path join $generated.0.path)
    let original_index = (open --raw $missing_index)
    rm $missing_index
    let negative = (with-env {CARGO_HOME: $missing_home, RUSTC: $rustc, CARGO_NET_OFFLINE: 'true'} { cd $consumer; do { ^$cargo generate-lockfile --offline } | complete })
    assert ($negative.exit_code != 0)
    assert ($negative.stderr | str contains $names.0)
    $original_index | save --raw $missing_index
    let resolution = (with-env {CARGO_HOME: $cargo_home, RUSTC: $rustc, CARGO_NET_OFFLINE: 'true'} {
        cd $consumer
        let gen = (do { ^$cargo generate-lockfile --offline } | complete)
        if $gen.exit_code != 0 { error make {msg: $gen.stderr} }
        do { ^$cargo metadata --offline --locked --format-version 1 } | complete
    })
    if $resolution.exit_code != 0 { error make {msg: $resolution.stderr} }
    let graph = ($resolution.stdout | from json)
    let node = ($graph.resolve.nodes | where {|x| $x.id | str contains $names.0 } | first)
    assert ('fast' in $node.features)
    assert (not ('default' in $node.features))
    rm -r $root
}

def main [] {
    if ($env.FUSUMA_TEST_RUST_190_INDEX? | default '') == '1' { run-tests } else { print 'Cargo 1.90 index semantics fixture NOT RUN; set FUSUMA_TEST_RUST_190_INDEX=1.' }
}

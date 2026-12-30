#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../registry/tectum_published_guard.nu [check-tectum-published]
const REGISTRY = 'registry+https://github.com/rust-lang/crates.io-index'

def fixture [] {
    let version = '0.5.0'
    let root = '/fixture/tectum'
    let id = $'path+file://($root)/crates/tectum-house-designer#0.1.0'
    let hash = ('a' | fill -w 64 -c 'a')
    let allowed = (['fusuma' 'fusuma-platform-desktop'] | each {|name| {name: $name, version: $version, checksum: $hash} })
    let deps = ($allowed | each {|p| {name: $p.name, source: $REGISTRY, path: null, registry: null} })
    let packages = ($allowed | each {|p| {name: $p.name, version: $version, id: $'($REGISTRY)#($p.name)@($version)', source: $REGISTRY, manifest_path: $'/tmp/cargo/registry/src/index-abc/($p.name)-($version)/Cargo.toml', dependencies: []} })
    let ids = ($packages | get id)
    let rootpkg = {name: 'tectum-house-designer', version: '0.1.0', id: $id, source: null, manifest_path: $'($root)/crates/tectum-house-designer/Cargo.toml', dependencies: $deps}
    let nodes = ([$id] | each {|n| {id: $n, dependencies: $ids} } | append ($ids | each {|n| {id: $n, dependencies: []} }))
    let metadata = {workspace_root: $root, workspace_members: [$id], packages: ([$rootpkg] | append $packages), resolve: {nodes: $nodes}}
    let lock_rows = ($allowed | each {|p| $'[[package]]
name = "($p.name)"
version = "($p.version)"
source = "($REGISTRY)"
checksum = "($p.checksum)"
' } | str join (char nl))
    let manifests = [{path: $'($root)/Cargo.toml', bytes: ('[workspace]' | into binary)} {path: $'($root)/crates/tectum-house-designer/Cargo.toml', bytes: ('[package]' | into binary)}]
    {version: $version, allowed: $allowed, metadata: $metadata, lock: $'version = 4
($lock_rows)', manifests: $manifests, configs: [{path: '/fixture/config.toml', bytes: ('' | into binary)}]}
}

def check [f: record] {
    check-tectum-published $f.version $f.allowed ($f.lock | into binary) ($f.metadata | to json --raw | into binary) $f.manifests $f.configs
}

def 'test published guard: synthetic positive is consistency only' [] {
    let f = (fixture)
    let r = (check $f)
    assert equal $r.outcome 'audited-snapshot-consistency-only'
    assert equal ($r.packages | get name) ['fusuma' 'fusuma-platform-desktop']
}

def 'test published guard: registry identity checksum and graph substitutions fail' [] {
    let f = (fixture)
    assert error {|| check ($f | update lock ($f.lock | str replace $REGISTRY 'git+https://example.invalid/repo')) }
    assert error {|| check ($f | update lock ($f.lock | str replace ('a' | fill -w 64 -c 'a') ('b' | fill -w 64 -c 'b'))) }
    assert error {|| check ($f | update metadata.packages.1.source null) }
    assert error {|| check ($f | update metadata.packages.1.id 'path+file:///fixture/fusuma#0.5.0') }
    assert error {|| check ($f | update metadata.packages.1.manifest_path '/fixture/fusuma/Cargo.toml') }
    assert error {|| check ($f | update metadata.packages.0.dependencies.0.path '/fixture/fusuma') }
    assert error {|| check ($f | update metadata.packages.0.dependencies.0 {|d| $d | reject path }) }
    assert error {|| check ($f | update metadata.packages.0.dependencies.0.source 'git+https://example.invalid/repo') }
    assert error {|| check ($f | update metadata.resolve.nodes.0.dependencies []) }
    assert error {|| check ($f | update metadata.packages.1.name 'fusuma-local') }
    assert error {|| check ($f | update version '0.4.0') }
    assert error {|| check ($f | update allowed ($f.allowed | append $f.allowed.0)) }
}

def 'test published guard: manifests and effective config reject overrides' [] {
    let f = (fixture)
    assert error {|| check ($f | update manifests ($f.manifests | first 1)) }
    assert error {|| check ($f | update manifests.0.bytes ('[patch.crates-io]\nfusuma = { path = "../fusuma" }' | str replace --all '\n' (char nl) | into binary)) }
    assert error {|| check ($f | update manifests.1.bytes ('[replace]' | into binary)) }
    assert error {|| check ($f | update configs.0.bytes ('[source.crates-io]\nreplace-with = "local"' | str replace --all '\n' (char nl) | into binary)) }
}

def 'test published guard: only reviewed profile config is accepted' [] {
    let f = (fixture)
    let safe = '[profile.dev]
debug = "line-tables-only"
[profile.dev.package."*"]
debug = false'
    let r = (check ($f | update configs.0.bytes ($safe | into binary)))
    assert equal $r.outcome 'audited-snapshot-consistency-only'
    assert equal $r.config_sha256.0.sha256 (($safe | into binary) | hash sha256)
    for partial in ['[profile.dev]\ndebug = "line-tables-only"' '[profile.dev.package."*"]\ndebug = false'] {
        let toml = ($partial | str replace --all '\n' (char nl))
        assert equal ((check ($f | update configs.0.bytes ($toml | into binary))).outcome) 'audited-snapshot-consistency-only'
    }
    for bad in [
        '[profile.dev]\ndebug = "full"'
        '[profile.dev]\ndebug = false'
        '[profile.dev]\ndebug = 0'
        '[profile.dev]\ndebug = "line-tables-only"\nopt-level = 0'
        '[profile.release]\ndebug = "line-tables-only"'
        '[profile.dev.package.foo]\ndebug = false'
        '[profile.dev.package."*"]\ndebug = false\n[profile.dev.package.foo]\ndebug = false'
        '[profile.dev.package."*"]\ndebug = true'
        '[profile.dev.package."*"]\ndebug = "false"'
        '[profile.dev.package."*"]\ndebug = false\nopt-level = 0'
        '[profile.dev.package."*"]\ndebug = false\n[env]\nRUSTFLAGS = "bad"'
        '[profile.dev]\ndebug = "line-tables-only"\n[source.crates-io]\nreplace-with = "local"'
        '[profile.dev]\ndebug = "line-tables-only"\n[registries.foo]\nindex = "https://example.invalid"'
        '[profile.dev]\ndebug = "line-tables-only"\n[patch.crates-io]\nfoo = { path = "foo" }'
        '[profile.dev]\ndebug = "line-tables-only"\n[build]\nrustflags = ["bad"]'
        'include = "other.toml"\n[profile.dev]\ndebug = "line-tables-only"'
        'profile = "dev"'
        'profile = []'
        '[profile]\ndev = "bad"'
        '[profile.dev]\npackage = []'
        '[profile.dev.package]\n"*" = []'
        '[profile.dev]'
        '[profile.dev.package]'
        '[profile.dev.package."*"]'
    ] {
        let toml = ($bad | str replace --all '\n' (char nl))
        # Prove these cases exercise policy, not just malformed TOML rejection.
        $toml | from toml | ignore
        assert error {|| check ($f | update configs.0.bytes ($toml | into binary)) }
    }
}

def 'test published guard: malformed and duplicate metadata fail' [] {
    let f = (fixture)
    assert error {|| check-tectum-published $f.version $f.allowed ($f.lock | into binary) ('{"packages":[],"packages":[]}' | into binary) $f.manifests $f.configs }
    assert error {|| check ($f | update metadata.packages ($f.metadata.packages | append $f.metadata.packages.1)) }
    assert error {|| check ($f | update metadata.resolve.nodes ($f.metadata.resolve.nodes | append $f.metadata.resolve.nodes.0)) }
}

def 'test published guard: CLI checks supplied evidence files' [] {
    let tmp = (^mktemp -d | str trim)
    let root = ($tmp | path join tectum)
    mkdir ($root | path join crates tectum-house-designer)
    let f = (fixture)
    let metadata_text = ($f.metadata | to json --raw | str replace --all '/fixture/tectum' $root)
    let metadata_path = ($tmp | path join metadata.json)
    let lock_path = ($tmp | path join Cargo.lock)
    let manifest = ($root | path join Cargo.toml)
    let member = ($root | path join crates tectum-house-designer Cargo.toml)
    let config = ($tmp | path join config.toml)
    $metadata_text | save --raw $metadata_path
    $f.lock | save --raw $lock_path
    '[workspace]' | save --raw $manifest
    '[package]' | save --raw $member
    '' | save --raw $config
    let spec = {version: $f.version, allowed: $f.allowed, lock: $lock_path, metadata: $metadata_path, manifests: [$manifest $member], configs: [$config]}
    let specpath = ($tmp | path join spec.json)
    $spec | to json --raw | save --raw $specpath
    let cli = ($env.CURRENT_FILE | path dirname | path join '..' ci tectum_published_guard.nu | path expand)
    let positive = (do { ^nu $cli $specpath } | complete)
    assert equal $positive.exit_code 0
    assert equal (($positive.stdout | from json).outcome) 'audited-snapshot-consistency-only'
    '[source.crates-io]' | save --force --raw $config
    let bad = (do { ^nu $cli $specpath } | complete)
    assert ($bad.exit_code != 0)
    rm -r $tmp
}

def main [] { run-tests }

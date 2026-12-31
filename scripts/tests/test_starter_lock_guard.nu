#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/starter_lock_guard.nu [check-starter-lock]
const REGISTRY = 'registry+https://github.com/rust-lang/crates.io-index'

def fixture [] {
    let hash = ('a' | fill -w 64 -c 'a')
    let allowed = (['fusuma' 'fusuma-platform-desktop'] | each {|name| {name: $name, version: '0.5.0', checksum: $hash} })
    let manifest = '[package]
name = "hello-world"
version = "0.1.0"
edition = "2024"
rust-version = "1.90"
[dependencies]
fusuma = "=0.5.0"
fusuma-platform-desktop = "=0.5.0"
[workspace]'
    let rows = ($allowed | each {|p| $'[[package]]
name = "($p.name)"
version = "($p.version)"
source = "($REGISTRY)"
checksum = "($p.checksum)"
' } | str join (char nl))
    let lock = $'version = 4
[[package]]
name = "hello-world"
version = "0.1.0"
dependencies = ["fusuma", "fusuma-platform-desktop"]
($rows)'
    {version: '0.5.0', allowed: $allowed, manifest: $manifest, lock: $lock}
}

def check [f: record] {
    check-starter-lock $f.version $f.allowed ($f.manifest | into binary) ($f.lock | into binary)
}

def 'test starter lock: synthetic pinned registry inventory passes' [] {
    let f = (fixture)
    let r = (check $f)
    assert equal $r.outcome 'starter-manifest-lock-consistency-only'
    assert equal $r.package 'hello-world'
    assert equal ($r.packages | get name) ['fusuma' 'fusuma-platform-desktop']
    assert equal $r.manifest_sha256 (($f.manifest | into binary) | hash sha256)
    assert equal $r.lock_sha256 (($f.lock | into binary) | hash sha256)
    let published = ($f | update version '0.4.0' | update allowed ($f.allowed | each {|p| $p | update version '0.4.0' }) | update manifest ($f.manifest | str replace --all '0.5.0' '0.4.0') | update lock ($f.lock | str replace --all '0.5.0' '0.4.0'))
    assert equal ((check $published).outcome) 'starter-manifest-lock-consistency-only'
}

def 'test starter lock: malformed or substituted manifest rejected' [] {
    let f = (fixture)
    for value in [
        '[patch.crates-io]\nfusuma = { path = "../fusuma" }'
        '[replace]\n"fusuma:0.5.0" = { path = "../fusuma" }'
        '[build-dependencies]\nfusuma = "=0.5.0"'
        '[target."cfg(unix)".dependencies]\nfusuma = "=0.5.0"'
    ] {
        let addition = ($value | str replace --all '\n' (char nl))
        assert error {|| check ($f | update manifest ($f.manifest + (char nl) + $addition)) }
    }
    assert error {|| check ($f | update manifest ($f.manifest | str replace '"=0.5.0"' '"0.5.0"')) }
    assert error {|| check ($f | update manifest ($f.manifest | str replace '"=0.5.0"' '{ path = "../fusuma" }')) }
    assert error {|| check ($f | update manifest ($f.manifest | str replace 'name = "hello-world"' 'name = "fusuma"')) }
    assert error {|| check ($f | update version '0.5.0-rc.1') }
}

def 'test starter lock: root and all project crate identities are bound' [] {
    let f = (fixture)
    assert error {|| check ($f | update lock ($f.lock | str replace 'name = "hello-world"' 'name = "else"')) }
    assert error {|| check ($f | update lock ($f.lock | str replace 'version = "0.1.0"' 'version = "0.1.1"')) }
    assert error {|| check ($f | update lock ($f.lock | str replace $REGISTRY 'git+https://example.invalid/repo')) }
    assert error {|| check ($f | update lock ($f.lock | str replace ('a' | fill -w 64 -c 'a') ('b' | fill -w 64 -c 'b'))) }
    assert error {|| check ($f | update lock ($f.lock | str replace 'version = "0.5.0"' 'version = "0.4.0"')) }
    assert error {|| check ($f | update lock ($f.lock + (char nl) + '[[package]]\nname = "fusuma-local"\nversion = "0.5.0"' | str replace --all '\n' (char nl))) }
    assert error {|| check ($f | update lock ($f.lock + (char nl) + ($f.lock | split row '[[package]]' | last | prepend '[[package]]' | str join))) }
    assert error {|| check ($f | update allowed ($f.allowed | append $f.allowed.0)) }
    assert error {|| check ($f | update allowed ($f.allowed | first 1)) }
    assert error {|| check ($f | update lock ($f.lock | str replace 'version = 4' 'version = 3')) }
}

def 'test starter lock: CLI accepts supplied files and rejects changed lock' [] {
    let tmp = (^mktemp -d | str trim)
    let f = (fixture)
    let manifest = ($tmp | path join Cargo.toml)
    let lock = ($tmp | path join Cargo.lock)
    let spec = ($tmp | path join spec.json)
    $f.manifest | save --raw $manifest
    $f.lock | save --raw $lock
    {version: $f.version, allowed: $f.allowed, manifest: $manifest, lock: $lock} | to json --raw | save --raw $spec
    let cli = ($env.CURRENT_FILE | path dirname | path join '..' ci starter_lock_guard.nu | path expand)
    let ok = (do { ^nu $cli $spec } | complete)
    assert equal $ok.exit_code 0
    assert equal (($ok.stdout | from json).outcome) 'starter-manifest-lock-consistency-only'
    ($f.lock | str replace $REGISTRY 'git+https://example.invalid') | save --force --raw $lock
    assert ((do { ^nu $cli $spec } | complete).exit_code != 0)
    rm -r $tmp
}

def main [] { run-tests }

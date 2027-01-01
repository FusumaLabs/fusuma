#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/starter_published_build.nu [selected-binary clean-ancestor-configs clean-cargo-home]
const REGISTRY = 'registry+https://github.com/rust-lang/crates.io-index'

def artifact [source: string, executable: string] {
    {reason: 'compiler-artifact', target: {name: 'hello-world', kind: [bin], src_path: $source}, profile: {test: false}, executable: $executable} | to json --raw
}

def 'test starter build: artifact identity, kind and target are mandatory' [] {
    let source = '/tmp/fresh/project/src/main.rs'
    let valid = (artifact $source '/tmp/fresh/target/bin')
    assert equal (selected-binary $valid 'hello-world' $source '/tmp/fresh/target') '/tmp/fresh/target/bin'
    assert error {|| selected-binary '' 'hello-world' $source '/tmp/fresh/target' }
    assert error {|| selected-binary ($valid + "\n" + $valid) 'hello-world' $source '/tmp/fresh/target' }
    assert error {|| selected-binary (artifact $source '/tmp/fresh/target-evil/bin') 'hello-world' $source '/tmp/fresh/target' }
    assert error {|| selected-binary (artifact '/checkout/src/main.rs' '/tmp/fresh/target/bin') 'hello-world' $source '/tmp/fresh/target' }
    assert error {|| selected-binary ($valid | str replace '"kind":["bin"]' '"kind":["test"]') 'hello-world' $source '/tmp/fresh/target' }
}

def 'test starter build: ancestor cargo directory is rejected' [] {
    let tmp = (^mktemp -d | str trim)
    mkdir ($tmp | path join child)
    clean-ancestor-configs ($tmp | path join child)
    mkdir ($tmp | path join .cargo)
    assert error {|| clean-ancestor-configs ($tmp | path join child) }
    mkdir ($tmp | path join home)
    clean-cargo-home ($tmp | path join home)
    ^ln -s ($tmp | path join missing) ($tmp | path join home config.toml)
    assert error {|| clean-cargo-home ($tmp | path join home) }
    rm -r $tmp
}

def 'test starter build: full synthetic run binds manifest and executable and rejects stale target' [] {
    let tmp = (^mktemp -d | str trim)
    let bin = ($tmp | path join fake-cargo.nu)
    let fake = '#!/usr/bin/env nu
def main [action?: string, --version(-V), --locked, --offline, --manifest-path: string, --target: string, --target-dir: string, --bin: string, --message-format: string] {
 if $version { print "synthetic cargo"; return }
 if $action != "build" or not $locked or not $offline or $target != "x86_64-unknown-linux-gnu" or $bin != "hello-world" or $message_format != "json" { error make {msg: "unexpected cargo invocation"} }
 let manifest = $manifest_path
 if $env.PWD != ($manifest | path dirname) or ("RUSTFLAGS" in ($env | columns)) or ("RUSTC_WRAPPER" in ($env | columns)) { error make {msg: "incorrect cwd or inherited overrides"} }
 let exe = ($target_dir | path join hello-world)
 "fake binary" | save --raw $exe
 {reason: "compiler-artifact", target: {name: "hello-world", kind: [bin], src_path: ($manifest | path dirname | path join src main.rs)}, profile: {test: false}, executable: $exe} | to json --raw | print
}'
    $fake | save --raw $bin
    ^chmod +x $bin
    let rustc = ($tmp | path join fake-rustc.nu)
    '#!/usr/bin/env nu
def main [--version(-V), --verbose(-v)] { print "synthetic rustc" }' | save --raw $rustc
    ^chmod +x $rustc
    mkdir ($tmp | path join cargo-home)
    mkdir ($tmp | path join rustup-home)
    let hash = ('a' | fill -w 64 -c 'a')
    let allowed = (['fusuma' 'fusuma-platform-desktop'] | each {|name| {name: $name, version: '0.4.0', checksum: $hash} })
    let manifest = '[package]
name = "hello-world"
version = "0.1.0"
edition = "2024"
rust-version = "1.90"
[dependencies]
fusuma = "=0.4.0"
fusuma-platform-desktop = "=0.4.0"
[workspace]'
    let rows = ($allowed | each {|p| $'[[package]]
name = "($p.name)"
version = "0.4.0"
source = "($REGISTRY)"
checksum = "($hash)"' } | str join "\n")
    $manifest | save --raw ($tmp | path join Cargo.toml)
    $'version = 4
[[package]]
name = "hello-world"
version = "0.1.0"
($rows)' | save --raw ($tmp | path join Cargo.lock)
    'fn main() {}' | save --raw ($tmp | path join main.rs)
    {version: '0.4.0', allowed: $allowed, manifest: ($tmp | path join Cargo.toml), lock: ($tmp | path join Cargo.lock), source: ($tmp | path join main.rs)} | to json --raw | save --raw ($tmp | path join spec.json)
    let script = ($env.CURRENT_FILE | path dirname | path join .. ci starter_published_build.nu | path expand --strict)
    let args = [$script ($tmp | path join spec.json) ($tmp | path join output) ($tmp | path join cargo-home) ($tmp | path join rustup-home) $bin $rustc --target x86_64-unknown-linux-gnu]
    let run = (with-env {RUSTFLAGS: '--cfg override_should_not_leak', RUSTC_WRAPPER: '/checkout/wrapper'} { do { ^nu ...$args } | complete })
    if $run.exit_code != 0 { print $run.stderr }
    assert equal $run.exit_code 0
    assert equal (open ($tmp | path join output receipt.json) | get outcome) 'starter-offline-build-only'
    assert ((do { ^nu ...$args } | complete).exit_code != 0)
    '[patch.crates-io]\nfusuma = { path = "../checkout" }' | save --append --raw ($tmp | path join Cargo.toml)
    let bad = ($args | update 2 ($tmp | path join rejected))
    assert ((do { ^nu ...$bad } | complete).exit_code != 0)
    assert not (($tmp | path join rejected receipt.json) | path exists)
    rm -r $tmp
}

def main [] { run-tests }

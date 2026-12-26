#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../registry/package_candidates.nu [package-members]

def 'test offline Cargo packages selected unpublished workspace members together' [] {
    let root = ($env.PWD | path join target $'registry-package-fixture-(random uuid)')
    let source = ($root | path join source)
    let home = ($root | path join cargo-home)
    mkdir ($source | path join a src) ($source | path join b src) $home
    '[workspace]
members = ["a", "b"]
resolver = "2"
' | save --raw ($source | path join Cargo.toml)
    '[package]
name = "unpub-fixture-tomo-a"
version = "0.5.0"
edition = "2021"
' | save --raw ($source | path join a Cargo.toml)
    '[package]
name = "unpub-fixture-tomo-b"
version = "0.5.0"
edition = "2021"
[dependencies]
unpub-fixture-tomo-a = { path = "../a", version = "=0.5.0" }
' | save --raw ($source | path join b Cargo.toml)
    'pub fn f() {}' | save --raw ($source | path join a src lib.rs)
    'pub fn g() { unpub_fixture_tomo_a::f(); }' | save --raw ($source | path join b src lib.rs)
    let cargo = (^rustup which --toolchain 1.90 cargo | str trim)
    let rustc = (^rustup which --toolchain 1.90 rustc | str trim)
    let generated = (with-env {CARGO_HOME: $home, RUSTC: $rustc, CARGO_NET_OFFLINE: 'true'} {
        cd $source
        do { ^$cargo generate-lockfile --offline } | complete
    })
    assert equal $generated.exit_code 0
    let names = ['unpub-fixture-tomo-a' 'unpub-fixture-tomo-b']
    let bad = ($root | path join missing-dependency)
    let failure = (try { package-members $source $bad $home [$names.1] '0.5.0' | ignore; null } catch {|err| $err.msg })
    assert ($failure != null)
    assert ($failure | str contains 'no matching package named')
    assert ($bad | path exists -n)
    let out = ($root | path join packaged)
    let result = (package-members $source $out $home $names '0.5.0')
    assert equal $result.outcome 'local-cargo-archives-only'
    assert equal ($result.packages | length) 2
    let archive = ($result.directory | path join 'unpub-fixture-tomo-b-0.5.0.crate')
    let extracted = (do { ^tar -xOzf $archive 'unpub-fixture-tomo-b-0.5.0/Cargo.toml' } | complete)
    assert equal $extracted.exit_code 0
    let dep = ($extracted.stdout | from toml | get dependencies.unpub-fixture-tomo-a)
    assert equal $dep.version '=0.5.0'
    assert equal ($dep | get -o path) null
    let repeated = (try { package-members $source $out $home $names '0.5.0' | ignore; false } catch { true })
    assert $repeated
    let overlap = (try { package-members $source ($source | path join illegal) $home $names '0.5.0' | ignore; false } catch { true })
    assert $overlap
    let duplicated = (try { package-members $source ($root | path join duplicate) $home [$names.0 $names.0] '0.5.0' | ignore; false } catch { true })
    assert $duplicated
    let wrong = ($root | path join wrong-version)
    let mismatch = (try { package-members $source $wrong $home $names '0.4.0' | ignore; false } catch { true })
    assert $mismatch
    assert ($wrong | path exists -n)
    let lock = ($source | path join Cargo.lock)
    (open --raw $lock | str replace 'version = "0.5.0"' 'version = "0.4.0"') | save --force --raw $lock
    let locked = (try { package-members $source ($root | path join stale-lock) $home $names '0.5.0' | ignore; null } catch {|err| $err.msg })
    assert ($locked != null)
    assert ($locked | str contains 'lock file')
    rm -r $root
}

def main [] {
    if ($env.FUSUMA_TEST_RUST_190_PACKAGE? | default '') == '1' {
        run-tests
    } else {
        print 'Cargo 1.90 packaging fixture NOT RUN; set FUSUMA_TEST_RUST_190_PACKAGE=1 to require it.'
    }
}

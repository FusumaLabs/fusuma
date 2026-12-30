#!/usr/bin/env nu
# Synthetic ELF and .debs only, no software installation or execution.
use std/assert
use ../linux-mobile/compare_rebuilds.nu [compare]

def rejects [f: closure] { assert (try { do $f | ignore; false } catch { true }) }

def make_set [dir: string, elf: binary] {
    let root = ($dir | path join root)
    mkdir ($root | path join DEBIAN) ($root | path join usr bin)
    'Package: fusuma-showcase-mobile
Version: 1.0
Architecture: arm64
Maintainer: Test <test@example.invalid>
Description: synthetic fixture
' | save ($root | path join DEBIAN control)
    $elf | save ($root | path join usr bin fusuma-showcase-mobile)
    'lock bytes' | save ($dir | path join lock)
    'vendor archive bytes' | save ($dir | path join archive)
    $elf | save ($dir | path join payload)
    # Normalize mtimes, modes, and archived ownership; two directories have distinct paths.
    for path in [$root ($root | path join DEBIAN) ($root | path join DEBIAN control) ($root | path join usr) ($root | path join usr bin) ($root | path join usr bin fusuma-showcase-mobile)] {
        let touched = (do { ^touch -t 202311142213.20 $path } | complete)
        assert equal $touched.exit_code 0
    }
    let package = ($dir | path join package.deb)
    let build = (with-env {SOURCE_DATE_EPOCH: '1700000000' TZ: 'UTC'} { do { ^dpkg-deb --root-owner-group --build $root $package } | complete })
    if $build.exit_code != 0 { error make {msg: $build.stderr} }
    {lock: ($dir | path join lock) archive: ($dir | path join archive) payload: ($dir | path join payload) package: $package}
}

def main [] {
    # Missing comparator must fail closed even before any inputs are read.
    let absent = {lock: 'missing' archive: 'missing' package: 'missing' payload: 'missing'}
    with-env { PATH: [] } { rejects { compare '1234567890abcdef1234567890abcdef12345678' 1700000000 $absent $absent 'missing' } }
    if (which dpkg-deb | is-empty) or (which cmp | is-empty) or (which touch | is-empty) or (which chmod | is-empty) or (which rustc | is-empty) {
        print 'Librem rebuild comparison: missing comparator rejected; package fixtures skipped (tools unavailable)'
        return
    }
    let dir = (mktemp -d)
    let reader = ($dir | path join reader)
    let built = (do { ^rustc --edition 2024 -D warnings scripts/linux-mobile/librem_deb_member.rs -o $reader } | complete)
    if $built.exit_code != 0 { error make {msg: $built.stderr} }
    let elf = ('7f454c460201010000000000000000000300b7000100000000000000000000000000000000000000000000000000000000000000400000000000000000000000' | decode hex)
    let a_dir = ($dir | path join a); let b_dir = ($dir | path join b)
    mkdir $a_dir $b_dir
    let a = (make_set $a_dir $elf); let b = (make_set $b_dir $elf)
    let sha = '1234567890abcdef1234567890abcdef12345678'
    let result = (compare $sha 1700000000 $a $b $reader)
    assert equal $result.equality 'byte-equal-at-comparison'
    assert equal $result.inventory.verification 'unverified-operator-inventory'
    assert equal $result.inventory.packaged_payload_binding.member 'usr/bin/fusuma-showcase-mobile'
    assert equal ($result | to json --indent 2) ((compare $sha 1700000000 $b $a $reader) | to json --indent 2)
    rejects { compare $sha 1700000000 $a $a $reader }
    rejects { compare $sha 1700000000 $a $b ($dir | path join missing-reader) }
    let fake = ($dir | path join fake); mkdir $fake
    '#!/bin/sh
exit 2
' | save ($fake | path join cmp)
    ^chmod 755 ($fake | path join cmp)
    with-env { PATH: ([$fake] ++ $env.PATH) } { rejects { compare $sha 1700000000 $a $b $reader } }
    # A comparison tool that changes a previously compared input exposes the final recheck.
    let actual_cmp = (which cmp | first | get path)
    $'#!/bin/sh
"($actual_cmp)" "$@"
status=$?
printf changed >> "($b.lock)"
exit "$status"
' | save --force ($fake | path join cmp)
    with-env { PATH: ([$fake] ++ $env.PATH) } { rejects { compare $sha 1700000000 $a $b $reader } }
    'lock bytes' | save --force $b.lock
    let cli = (do { ^nu --no-config-file scripts/linux-mobile/compare_rebuilds.nu --commit $sha --epoch 1700000000 --lock-a $a.lock --archive-a $a.archive --package-a $a.package --payload-a $a.payload --lock-b $b.lock --archive-b $b.archive --package-b $b.package --payload-b $b.payload --reader $reader } | complete)
    assert equal $cli.exit_code 0
    assert equal ($cli.stdout | from json) $result
    let missing = (do { ^nu --no-config-file scripts/linux-mobile/compare_rebuilds.nu --commit $sha } | complete)
    assert ($missing.exit_code != 0)
    'different lock' | save --force $b.lock
    rejects { compare $sha 1700000000 $a $b $reader }
    'lock bytes' | save --force $b.lock
    ($elf ++ 0x[01]) | save --force $b.payload
    rejects { compare $sha 1700000000 $a $b $reader }
    $elf | save --force $b.payload
    'different package' | save --force $b.package
    rejects { compare $sha 1700000000 $a $b $reader }
    rm -r $dir
    print 'Librem rebuild comparison: synthetic package equality and rejection controls passed'
}

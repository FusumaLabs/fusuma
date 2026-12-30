#!/usr/bin/env nu
# Synthetic package only; no installation or archive extraction.
use std/assert
use ../linux-mobile/derivative_manifest.nu [manifest validate_deb validate_payload bind_payload]

def rejects [f: closure] { assert (try { do $f | ignore; false } catch { true }) }
def main [] {
    let dir = (mktemp -d)
    let reader = ($dir | path join reader)
    let built = (do { ^rustc --edition 2024 -D warnings scripts/linux-mobile/librem_deb_member.rs -o $reader } | complete)
    assert equal $built.exit_code 0
    if (which dpkg-deb | is-empty) {
        print 'dpkg-deb unavailable: synthetic package control not run'
        rm -r $dir
        return
    }
    let lock = ($dir | path join lock); 'lock' | save $lock
    let source = ($dir | path join source); 'source' | save $source
    let root = ($dir | path join package)
    mkdir ($root | path join DEBIAN) ($root | path join usr bin)
    'Package: fusuma-showcase-mobile
Version: 1.0
Architecture: arm64
Maintainer: Test <test@example.invalid>
Description: synthetic fixture
' | save ($root | path join DEBIAN control)
    let elf = ('7f454c460201010000000000000000000300b7000100000000000000000000000000000000000000000000000000000000000000400000000000000000000000' | decode hex)
    let staged = ($dir | path join staged); $elf | save $staged
    $elf | save ($root | path join usr bin fusuma-showcase-mobile)
    let package = ($dir | path join package.deb)
    let b = (do { ^dpkg-deb --build $root $package } | complete)
    assert equal $b.exit_code 0
    let inv = (manifest '1234567890abcdef1234567890abcdef12345678' 1700000000 $lock $source $package)
    let checked = (validate_payload (validate_deb $inv $package) $staged)
    let direct = (do { ^$reader $package $staged } | complete)
    if $direct.exit_code != 0 { print $direct.stderr }
    assert equal $direct.exit_code 0
    let result = (bind_payload $checked $package $staged $reader)
    assert equal $result.packaged_payload_binding.member 'usr/bin/fusuma-showcase-mobile'
    assert equal $result.verification 'unverified-operator-inventory'
    rejects { bind_payload $inv $package $staged $reader }
    rejects { bind_payload $checked $package $staged ($dir | path join missing) }
    let different = ($dir | path join different)
    ($elf ++ 0x[01]) | save $different
    rejects { bind_payload $checked $package $different $reader }
    let bad = (do { ^$reader $package $different } | complete)
    assert ($bad.exit_code != 0)
    let cli = (do { ^nu --no-config-file scripts/linux-mobile/derivative_manifest.nu --commit '1234567890abcdef1234567890abcdef12345678' --epoch 1700000000 --lockfile $lock --archive $source --package $package --validate-deb --staged-payload $staged --bind-reader $reader } | complete)
    if $cli.exit_code != 0 { print $cli.stderr }
    assert equal $cli.exit_code 0
    assert equal ($cli.stdout | from json | get packaged_payload_binding.member) 'usr/bin/fusuma-showcase-mobile'
    rm -r $dir
    print 'Librem package member binding: synthetic deb and mismatch controls passed'
}

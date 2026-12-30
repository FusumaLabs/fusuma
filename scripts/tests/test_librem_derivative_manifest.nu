#!/usr/bin/env nu
# Synthetic packaging inventory only: no package build, install or device run.
use std/assert
use ../linux-mobile/derivative_manifest.nu [manifest]

def rejects [f: closure] { assert (try { do $f | ignore; false } catch { true }) }

def main [] {
    let scratch = (mktemp -d)
    let a = ($scratch | path join a)
    let b = ($scratch | path join b)
    mkdir $a $b
    for d in [$a $b] {
        'lock bytes' | save ($d | path join lock)
        'vendored bytes' | save ($d | path join source)
        'package bytes' | save ($d | path join package)
    }
    let sha = '1234567890abcdef1234567890abcdef12345678'
    let m = (manifest $sha 1700000000 ($a | path join lock) ($a | path join source) ($a | path join package))
    let n = (manifest $sha 1700000000 ($b | path join lock) ($b | path join source) ($b | path join package))
    assert equal ($m | to json --indent 2) ($n | to json --indent 2)
    assert equal $m.target_intent 'pureos-librem5-phosh-aarch64'
    assert equal $m.verification 'unverified-operator-inventory'
    assert equal $m.cargo_lock.bytes 10
    assert equal $m.cargo_lock.sha256 ('lock bytes' | hash sha256)
    assert equal $m.vendored_source_archive.sha256 ('vendored bytes' | hash sha256)
    assert equal $m.deb_package.sha256 ('package bytes' | hash sha256)
    'changed' | save --force ($b | path join package)
    assert (($m.deb_package.sha256) != (manifest $sha 1700000000 ($b | path join lock) ($b | path join source) ($b | path join package)).deb_package.sha256)
    rejects { manifest 'bad' 1700000000 ($a | path join lock) ($a | path join source) ($a | path join package) }
    rejects { manifest ('0' | fill -a right -c '0' -w 40) 1700000000 ($a | path join lock) ($a | path join source) ($a | path join package) }
    rejects { manifest $sha 0 ($a | path join lock) ($a | path join source) ($a | path join package) }
    rejects { manifest $sha 1700000000 ($a | path join missing) ($a | path join source) ($a | path join package) }
    rejects { manifest $sha 1700000000 $a ($a | path join source) ($a | path join package) }
    '' | save ($a | path join empty)
    rejects { manifest $sha 1700000000 ($a | path join empty) ($a | path join source) ($a | path join package) }
    cp ($a | path join lock) ($a | path join duplicate)
    rejects { manifest $sha 1700000000 ($a | path join lock) ($a | path join duplicate) ($a | path join package) }
    ^ln -s ($a | path join package) ($a | path join link)
    rejects { manifest $sha 1700000000 ($a | path join lock) ($a | path join source) ($a | path join link) }
    rm -r $scratch
    print 'Librem 5 package inventory: synthetic controls passed; no package or device verification'
}

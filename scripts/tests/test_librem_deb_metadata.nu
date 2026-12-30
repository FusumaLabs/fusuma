#!/usr/bin/env nu
# Synthetic control metadata only; never installs or executes a package.
use std/assert
use ../linux-mobile/derivative_manifest.nu [manifest validate_deb]

def rejects [f: closure] { assert (try { do $f | ignore; false } catch { true }) }

def make_deb [dir: string, name: string, package: string, arch: string] {
    let root = ($dir | path join $name)
    mkdir ($root | path join DEBIAN)
    $"Package: ($package)\nVersion: 1.0\nArchitecture: ($arch)\nMaintainer: Test <test@example.invalid>\nDescription: synthetic fixture\n" | save ($root | path join DEBIAN control)
    let out = ($dir | path join $"($name).deb")
    let result = (do { ^dpkg-deb --build $root $out } | complete)
    if $result.exit_code != 0 { error make {msg: $"cannot build synthetic deb: ($result.stderr)"} }
    $out
}

def main [] {
    let dir = (mktemp -d)
    let lock = ($dir | path join lock); let source = ($dir | path join source)
    'synthetic lock' | save $lock; 'synthetic archive' | save $source
    let commit = '1234567890abcdef1234567890abcdef12345678'
    # Absence is an error even if the package digest and length match.
    let bogus = ($dir | path join bogus); 'not a deb' | save $bogus
    let b = (manifest $commit 1700000000 $lock $source $bogus)
    with-env { PATH: [] } { rejects { validate_deb $b $bogus } }
    if (which dpkg-deb | is-empty) {
        print 'dpkg-deb unavailable: fail-closed control passed; package fixtures not run'
        rm -r $dir
        return
    }
    rejects { validate_deb $b $bogus }
    let valid = (make_deb $dir valid fusuma-showcase-mobile arm64)
    let wrong_name = (make_deb $dir wrong-name other-package arm64)
    let wrong_arch = (make_deb $dir wrong-arch fusuma-showcase-mobile amd64)
    let missing_root = ($dir | path join missing-arch)
    mkdir ($missing_root | path join DEBIAN)
    'Package: fusuma-showcase-mobile
Version: 1.0
Maintainer: Test <test@example.invalid>
Description: missing architecture
' | save ($missing_root | path join DEBIAN control)
    let missing_arch = ($dir | path join missing-arch.deb)
    let built = (do { ^dpkg-deb --build --nocheck $missing_root $missing_arch } | complete)
    assert equal $built.exit_code 0
    let good = (manifest $commit 1700000000 $lock $source $valid)
    let observed = (validate_deb $good $valid)
    assert equal $observed.deb_package $good.deb_package
    assert equal $observed.deb_declared_metadata {package: fusuma-showcase-mobile architecture: arm64 reader: dpkg-deb scope: declared-control-fields-only}
    assert equal $observed.verification 'unverified-operator-inventory'
    rejects { validate_deb $good $wrong_name }
    rejects { validate_deb (manifest $commit 1700000000 $lock $source $wrong_name) $wrong_name }
    rejects { validate_deb (manifest $commit 1700000000 $lock $source $wrong_arch) $wrong_arch }
    rejects { validate_deb (manifest $commit 1700000000 $lock $source $missing_arch) $missing_arch }
    rejects { validate_deb ($good | update schema 'other') $valid }
    let cli = (do { ^nu --no-config-file scripts/linux-mobile/derivative_manifest.nu --commit $commit --epoch 1700000000 --lockfile $lock --archive $source --package $valid --validate-deb } | complete)
    assert equal $cli.exit_code 0
    assert equal ($cli.stdout | from json | get deb_package) $good.deb_package
    assert equal ($cli.stdout | from json | get deb_declared_metadata.architecture) arm64
    cp $valid ($dir | path join copy.deb)
    assert equal (validate_deb $good ($dir | path join copy.deb)).deb_declared_metadata $observed.deb_declared_metadata
    rm -r $dir
    print 'Librem deb declared metadata: synthetic positive and fail-closed controls passed'
}

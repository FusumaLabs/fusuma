#!/usr/bin/env nu
use std/assert
use runner.nu *

const ROOT = (path self | path dirname | path dirname | path dirname)
const DIR = ($ROOT | path join examples showcase-mobile linux packaging)

# Contract checks for package source only. They do not build, install or execute an app.
def 'test linux mobile packaging: native recipes agree on source identity and files' [] {
    let apk = (open --raw ($DIR | path join alpine APKBUILD))
    let rules = (open --raw ($DIR | path join debian rules))
    let control = (open --raw ($DIR | path join debian control))
    let changelog = (open --raw ($DIR | path join debian changelog))
    let desktop = (open --raw ($ROOT | path join examples showcase-mobile linux org.fusuma.Showcase.desktop))
    assert ($apk | str contains 'pkgver=0.4.0')
    assert ($rules | str contains "#fusuma-showcase-mobile@0.4.0")
    assert ($changelog | str starts-with 'fusuma-showcase-mobile (0.4.0-1)')
    assert ($apk | str contains 'cargo pkgid --frozen')
    assert ($rules | str contains 'cargo pkgid --frozen')
    for recipe in [$apk $rules] {
        assert ($recipe | str contains 'CARGO_HOME')
        assert ($recipe | str contains 'vendored-sources')
        assert ($recipe | str contains 'cargo build --frozen --release -p fusuma-showcase-mobile')
        assert ($recipe | str contains '--features fusuma-platform-desktop/accessibility')
        assert ($recipe | str contains '/usr/bin/fusuma-showcase-mobile')
        assert ($recipe | str contains '/usr/share/applications/org.fusuma.Showcase.desktop')
    }
    assert ($control | str contains 'Architecture: any')
    assert ($control | str contains '${shlibs:Depends}')
    assert ($apk | str contains 'arch="all"')
    assert equal ($desktop | lines | where {|line| $line == 'Exec=fusuma-showcase-mobile'} | length) 1
    assert ($desktop | str contains 'X-Purism-FormFactor=Workstation;Mobile;')
}

def 'test linux mobile packaging: no checksum or test pass is fabricated' [] {
    let apk = (open --raw ($DIR | path join alpine APKBUILD))
    let rules = (open --raw ($DIR | path join debian rules))
    let docs = (open --raw ($DIR | path join README.md))
    assert ($apk | str contains 'sha512sums=""')
    assert ($apk | str contains 'options="!check"')
    assert ($rules | str contains 'override_dh_auto_test:')
    assert ($docs | str contains 'does not run Rust or device tests')
    assert ($docs | str contains 'No package recipe here has yet been built')
}

def main [] { run-tests }

#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../mobile/ubuntu_touch_click.nu [target validate-manifest validate-desktop validate-elf validate-members inspect]

def manifest [arch: string] { {name: showcase.fusumalabs, framework: ubuntu-sdk-20.04, architecture: $arch, hooks: {showcase: {apparmor: apparmor.json, desktop: showcase.desktop}}} }
def policy [] { {policy_groups: [], policy_version: 20.04} }

def 'test Click target validates manifest and rejects unreviewed privilege changes' [] {
    validate-manifest (manifest arm64) (policy) arm64
    validate-manifest (manifest armhf) (policy) armhf
    assert error {|| validate-manifest (manifest armhf) (policy) arm64 }
    assert error {|| validate-manifest ((manifest arm64) | update framework ubuntu-sdk-16.04) (policy) arm64 }
    assert error {|| validate-manifest ((manifest arm64) | update hooks.showcase.desktop other.desktop) (policy) arm64 }
    assert error {|| validate-manifest ((manifest arm64) | upsert hooks.other {desktop: other.desktop}) (policy) arm64 }
    assert error {|| validate-manifest (manifest arm64) ((policy) | update policy_groups [networking]) arm64 }
    assert error {|| target all }
}

def 'test Click entries must be exact and unique' [] {
    let good = ['./manifest.json' './apparmor.json' './showcase.desktop' './showcase.svg' './lib/aarch64-linux-gnu/bin/fusuma-lomiri']
    assert equal (validate-members $good arm64) './lib/aarch64-linux-gnu/bin/fusuma-lomiri'
    assert error {|| validate-members ($good | skip 1) arm64 }
    assert error {|| validate-members ($good | append './manifest.json') arm64 }
    assert error {|| validate-members $good armhf }
}

def 'test Click desktop requires exact unambiguous Fusuma launch' [] {
    validate-desktop "[Desktop Entry]\nExec=fusuma-lomiri\nX-Lomiri-Touch=true\n"
    assert error {|| validate-desktop "Exec=fusuma-lomiri\nExec=other\nX-Lomiri-Touch=true\n" }
    assert error {|| validate-desktop "Exec=fusuma-lomiri\n" }
    assert error {|| validate-desktop "Exec=other\nX-Lomiri-Touch=true\n" }
}

def 'test Click ELF verifies executable kind class byte order and machine' [] {
    let a64 = 0x[7f 45 4c 46 02 01 01 00 00 00 00 00 00 00 00 00 03 00 b7 00]
    let arm = 0x[7f 45 4c 46 01 01 01 00 00 00 00 00 00 00 00 00 02 00 28 00]
    validate-elf $a64 arm64
    validate-elf $arm armhf
    assert error {|| validate-elf $a64 armhf }
    assert error {|| validate-elf 0x[7f 45 4c 46] arm64 }
    assert error {|| validate-elf 0x[7f 45 4c 46 02 02 01 00 00 00 00 00 00 00 00 00 03 00 b7 00] arm64 }
    assert error {|| validate-elf 0x[7f 45 4c 46 02 01 01 00 00 00 00 00 00 00 00 00 01 00 b7 00] arm64 }
}

# Synthetic archive and reviewer exercise plumbing, not Click review acceptance.
def 'test Click inspection checks real archive bytes and review tool exit' [] {
    let root = (^mktemp -d | str trim)
    let pkg = ($root | path join pkg)
    let bin = ($root | path join bin)
    mkdir ($pkg | path join DEBIAN) ($pkg | path join lib aarch64-linux-gnu bin) $bin
    "Package: showcase.fusumalabs\nVersion: 0.1.0\nArchitecture: arm64\nMaintainer: Test <test@example.invalid>\nDescription: Synthetic only\n" | save ($pkg | path join DEBIAN control)
    manifest arm64 | to json | save ($pkg | path join manifest.json)
    policy | to json | save ($pkg | path join apparmor.json)
    "[Desktop Entry]\nExec=fusuma-lomiri\nX-Lomiri-Touch=true\n" | save ($pkg | path join showcase.desktop)
    'synthetic svg' | save ($pkg | path join showcase.svg)
    0x[7f 45 4c 46 02 01 01 00 00 00 00 00 00 00 00 00 03 00 b7 00] | save ($pkg | path join lib aarch64-linux-gnu bin fusuma-lomiri)
    let click = ($root | path join synthetic.click)
    let build = (do { ^dpkg-deb --build $pkg $click } | complete)
    assert equal $build.exit_code 0
    let review = ($bin | path join click-review)
    "#!/usr/bin/env nu\ndef main [...args: string] { if ($env.TEST_REVIEW_FAIL? | default '') == '1' { exit 7 }; print 'synthetic review only' }\n" | save $review
    ^chmod +x $review
    with-env {PATH: ([$bin] | append $env.PATH)} {
        inspect $click arm64
        assert error {|| inspect $click armhf }
        with-env {TEST_REVIEW_FAIL: '1'} { assert error {|| inspect $click arm64 } }
    }
    rm -r $root
}

def main [] { run-tests }

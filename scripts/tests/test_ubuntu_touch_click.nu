#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../mobile/ubuntu_touch_click.nu [target validate-manifest validate-desktop validate-elf validate-members inspect]
const ROOT = (path self | path dirname | path join '..' '..' | path expand)

def manifest [arch: string] { {name: showcase.fusumalabs, framework: ubuntu-sdk-20.04, architecture: $arch, hooks: {showcase: {apparmor: apparmor.json, desktop: showcase.desktop}}} }
def policy [] { {policy_groups: [], policy_version: 20.04} }

def 'test Click target validates manifest and rejects unreviewed privilege changes' [] {
    validate-manifest (manifest arm64) (policy) arm64
    validate-manifest (manifest armhf) (policy) armhf
    let source = ($ROOT | path join examples showcase-mobile ubuntu-touch showcase)
    let actual_manifest = (open --raw ($source | path join manifest.json) | str replace '@CLICK_ARCH@' 'arm64' | from json)
    validate-manifest $actual_manifest (open ($source | path join apparmor.json)) arm64
    assert error {|| validate-manifest (manifest armhf) (policy) arm64 }
    assert error {|| validate-manifest ((manifest arm64) | update framework ubuntu-sdk-16.04) (policy) arm64 }
    assert error {|| validate-manifest ((manifest arm64) | update hooks.showcase.desktop other.desktop) (policy) arm64 }
    assert error {|| validate-manifest ((manifest arm64) | upsert hooks.other {desktop: other.desktop}) (policy) arm64 }
    # Extra hook registrations and AppArmor fields must not piggyback on reviewed values.
    assert error {|| validate-manifest ((manifest arm64) | upsert hooks.showcase.url-dispatcher other.json) (policy) arm64 }
    assert error {|| validate-manifest ((manifest arm64) | upsert hooks.showcase.content-hub other.json) (policy) arm64 }
    assert error {|| validate-manifest (manifest arm64) ((policy) | update policy_groups [networking]) arm64 }
    assert error {|| validate-manifest (manifest arm64) ((policy) | upsert read_path ['/home/phablet/**']) arm64 }
    assert error {|| validate-manifest (manifest arm64) ((policy) | upsert write_path ['/home/phablet/**']) arm64 }
    assert error {|| validate-manifest (manifest arm64) ((policy) | upsert policy_vendor 'unreviewed') arm64 }
    assert error {|| target all }
}

def 'test Click entries must be exact and unique' [] {
    let good = ['./manifest.json' './apparmor.json' './showcase.desktop' './showcase.svg' './lib/aarch64-linux-gnu/bin/fusuma-lomiri']
    assert equal (validate-members $good arm64) './lib/aarch64-linux-gnu/bin/fusuma-lomiri'
    assert error {|| validate-members ($good | skip 1) arm64 }
    assert error {|| validate-members ($good | append './manifest.json') arm64 }
    assert error {|| validate-members $good armhf }
}

def desktop [] { "[Desktop Entry]\nName=Fusuma showcase\nExec=fusuma-lomiri\nIcon=showcase.svg\nTerminal=false\nType=Application\nX-Lomiri-Touch=true\n" }

def 'test Click desktop requires one reviewed unambiguous launch section' [] {
    let good = (desktop)
    validate-desktop $good
    validate-desktop "[Desktop Entry]\nType=Application\nIcon=showcase.svg\nExec=fusuma-lomiri\nTerminal=false\nName=Fusuma showcase\nX-Lomiri-Touch=true\n"
    validate-desktop (open --raw ($ROOT | path join examples showcase-mobile ubuntu-touch showcase showcase.desktop))
    validate-desktop $"# comment\n\n($good)"
    assert error {|| validate-desktop '' }
    assert error {|| validate-desktop ($good | str replace '[Desktop Entry]' '[Other]') }
    assert error {|| validate-desktop ($good | str replace 'Exec=fusuma-lomiri' '[Other]\nExec=fusuma-lomiri') }
    assert error {|| validate-desktop ($good | str replace 'Exec=fusuma-lomiri' 'Exec=other') }
    assert error {|| validate-desktop ($good + 'Exec=other\n') }
    assert error {|| validate-desktop ($good + 'X-Lomiri-Touch=false\n') }
    assert error {|| validate-desktop ($good | str replace 'X-Lomiri-Touch=true' '') }
    assert error {|| validate-desktop ($good | str replace 'Type=Application' 'Type=Link') }
    assert error {|| validate-desktop ($good | str replace 'Terminal=false' 'Terminal=true') }
    assert error {|| validate-desktop ($good + 'DBusActivatable=true\n') }
    assert error {|| validate-desktop ($good + 'TryExec=other\n') }
    assert error {|| validate-desktop ($good + '[Desktop Entry]\n') }
    assert error {|| validate-desktop ($good | str replace 'Icon=showcase.svg' 'Icon=other.svg') }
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
    desktop | save ($pkg | path join showcase.desktop)
    'synthetic svg' | save ($pkg | path join showcase.svg)
    0x[7f 45 4c 46 02 01 01 00 00 00 00 00 00 00 00 00 03 00 b7 00] | save ($pkg | path join lib aarch64-linux-gnu bin fusuma-lomiri)
    let click = ($root | path join synthetic.click)
    let build = (do { ^dpkg-deb --build $pkg $click } | complete)
    assert equal $build.exit_code 0
    (desktop) + "X-Lomiri-Touch=false\n" | save -f ($pkg | path join showcase.desktop)
    let bad_click = ($root | path join ambiguous.click)
    let bad_build = (do { ^dpkg-deb --build $pkg $bad_click } | complete)
    assert equal $bad_build.exit_code 0
    desktop | save -f ($pkg | path join showcase.desktop)
    (manifest arm64 | upsert hooks.showcase.url-dispatcher other.json) | to json | save -f ($pkg | path join manifest.json)
    let extra_hook_click = ($root | path join extra-hook.click)
    assert equal (do { ^dpkg-deb --build $pkg $extra_hook_click } | complete).exit_code 0
    manifest arm64 | to json | save -f ($pkg | path join manifest.json)
    (policy | upsert write_path ['/home/phablet/**']) | to json | save -f ($pkg | path join apparmor.json)
    let extra_policy_click = ($root | path join extra-policy.click)
    assert equal (do { ^dpkg-deb --build $pkg $extra_policy_click } | complete).exit_code 0
    let review = ($bin | path join click-review)
    "#!/usr/bin/env nu\ndef main [...args: string] { if ($env.TEST_REVIEW_FAIL? | default '') == '1' { exit 7 }; print 'synthetic review only' }\n" | save $review
    ^chmod +x $review
    with-env {PATH: ([$bin] | append $env.PATH)} {
        inspect $click arm64
        assert error {|| inspect $bad_click arm64 }
        assert error {|| inspect $extra_hook_click arm64 }
        assert error {|| inspect $extra_policy_click arm64 }
        assert error {|| inspect $click armhf }
        with-env {TEST_REVIEW_FAIL: '1'} { assert error {|| inspect $click arm64 } }
    }
    rm -r $root
}

def main [] { run-tests }

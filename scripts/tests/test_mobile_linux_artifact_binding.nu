#!/usr/bin/env nu
# Synthetic command-line controls: fake compiler/Cargo/uname, no build or device.
use std/assert
use runner.nu *
const ROOT = (path self | path dirname | path join '..' '..')

# On non-Linux hosts only, replace the two OS gates in a scratch copy. The
# exercised build, output selection and validation code are otherwise unchanged.
def setup [] {
    let tmp = (mktemp -d | str trim)
    mkdir ($tmp | path join scripts ci) ($tmp | path join bin)
    for file in [scripts/ci/mobile_qualification.nu scripts/linux-mobile.nu] {
        mut text = (open --raw ($ROOT | path join $file))
        if $nu.os-info.name != 'linux' {
            $text = ($text | str replace --all '$nu.os-info.name' "'linux'")
        }
        $text | save ($tmp | path join $file)
    }
    let uname = ($tmp | path join bin uname)
    let rustc = ($tmp | path join bin rustc)
    let cargo = ($tmp | path join bin cargo)
    '#!/bin/sh
printf "aarch64\\n"
' | save $uname
    '#!/bin/sh
printf "rustc 1.90.0\\nhost: %s\\nrelease: 1.90.0\\n" "$FAKE_HOST"
' | save $rustc
    '#!/bin/sh
printf "%s\\n" "$*" >> "$FAKE_CARGO_LOG"
if [ "$1" = build ] && [ "$FAKE_SKIP_OUTPUT" != 1 ]; then
  while [ "$#" -gt 0 ]; do
    if [ "$1" = --target ]; then shift; target="$1"; break; fi
    shift
  done
  [ -n "$target" ] || exit 9
  mkdir -p "$CARGO_TARGET_DIR/$target/release"
  printf NEW > "$CARGO_TARGET_DIR/$target/release/fusuma-showcase-mobile"
fi
' | save $cargo
    ^chmod +x $uname $rustc $cargo
    assert equal $env.LAST_EXIT_CODE 0
    $tmp
}

def invoke [tmp: string, host: string, skip: string = '0'] {
    let path = ($env.PATH | prepend ($tmp | path join bin))
    let result = (with-env {
        PATH: $path
        RUSTC: ($tmp | path join bin rustc)
        CARGO_BUILD_TARGET: 'x86_64-unknown-linux-gnu'
        CARGO_TARGET_DIR: ($tmp | path join inherited-other-target)
        FAKE_HOST: $host
        FAKE_CARGO_LOG: ($tmp | path join cargo.log)
        FAKE_SKIP_OUTPUT: $skip
    } {
        cd $tmp
        do { ^nu --no-config-file scripts/ci/mobile_qualification.nu linux-arm64 } | complete
    })
    $result
}

def 'test Linux ARM64 lane binds build and uploaded artifact to fresh explicit target dir' [] {
    let tmp = (setup)
    let stale = ($tmp | path join target aarch64-unknown-linux-gnu release fusuma-showcase-mobile)
    mkdir ($stale | path dirname)
    'STALE' | save $stale
    let r = (invoke $tmp aarch64-unknown-linux-gnu)
    assert equal $r.exit_code 0
    let actual = ($tmp | path join target mobile-qualification-linux-arm64 aarch64-unknown-linux-gnu release fusuma-showcase-mobile)
    assert equal (open --raw $actual) 'NEW'
    assert equal (open --raw $stale) 'STALE'
    assert not (($tmp | path join inherited-other-target) | path exists)
    let calls = (open --raw ($tmp | path join cargo.log) | lines)
    assert equal ($calls | length) 2
    assert equal $calls.0 'fetch --locked'
    assert ($calls.1 | str contains 'build --locked --offline --release -j 2')
    assert ($calls.1 | str ends-with '--target aarch64-unknown-linux-gnu')
    rm -r $tmp
}

def 'test Linux ARM64 lane rejects wrong compiler, preexisting output and missing build output' [] {
    let wrong = (setup)
    let r = (invoke $wrong aarch64-unknown-linux-musl)
    assert ($r.exit_code != 0)
    assert ($r.stderr | str contains 'aarch64-unknown-linux-gnu compiler host')
    assert not (($wrong | path join cargo.log) | path exists)
    rm -r $wrong

    let old = (setup)
    let stale = ($old | path join target mobile-qualification-linux-arm64 aarch64-unknown-linux-gnu release fusuma-showcase-mobile)
    mkdir ($stale | path dirname)
    'STALE' | save $stale
    let r = (invoke $old aarch64-unknown-linux-gnu)
    assert ($r.exit_code != 0)
    assert ($r.stderr | str contains 'target directory must be fresh')
    assert equal (open --raw $stale) 'STALE'
    assert not (($old | path join cargo.log) | path exists)
    rm -r $old

    let dangling = (setup)
    let target_dir = ($dangling | path join target mobile-qualification-linux-arm64)
    mkdir ($target_dir | path dirname)
    ^ln -s ($dangling | path join nonexistent) $target_dir
    assert equal $env.LAST_EXIT_CODE 0
    let r = (invoke $dangling aarch64-unknown-linux-gnu)
    assert ($r.exit_code != 0)
    assert ($r.stderr | str contains 'target directory must be fresh')
    assert not (($dangling | path join cargo.log) | path exists)
    rm -r $dangling

    let empty = (setup)
    let r = (invoke $empty aarch64-unknown-linux-gnu '1')
    assert ($r.exit_code != 0)
    assert ($r.stderr | str contains 'missing or empty artifact')
    rm -r $empty
}

def main [] { run-tests }

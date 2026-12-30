#!/usr/bin/env nu
# Fake compiler and Cargo: no builds, compositor or device are run.
use std/assert
use runner.nu *
const ROOT = (path self | path dirname | path join '..' '..')

def setup [] {
    let tmp = (mktemp -d | str trim)
    mkdir ($tmp | path join scripts ci) ($tmp | path join bin)
    for file in [scripts/ci/mobile_sway_build.nu scripts/linux-mobile.nu] {
        mut text = (open --raw ($ROOT | path join $file))
        if $nu.os-info.name != 'linux' { $text = ($text | str replace --all '$nu.os-info.name' "'linux'") }
        $text | save ($tmp | path join $file)
    }
    let rustc = ($tmp | path join bin rustc)
    let cargo = ($tmp | path join bin cargo)
    '#!/bin/sh
printf "rustc 1.90.0\nhost: %s\nrelease: 1.90.0\n" "$FAKE_HOST"
' | save $rustc
    '#!/bin/sh
printf "%s\n" "$*" >> "$FAKE_CARGO_LOG"
if [ "$FAKE_SKIP_OUTPUT" != 1 ]; then
  while [ "$#" -gt 0 ]; do
    if [ "$1" = --target ]; then shift; target="$1"; break; fi
    shift
  done
  [ -n "$target" ] || exit 9
  mkdir -p "$CARGO_TARGET_DIR/$target/release"
  if [ "$FAKE_SKIP_OUTPUT" = 2 ]; then
    : > "$CARGO_TARGET_DIR/$target/release/fusuma-showcase-mobile"
  else
    printf NEW > "$CARGO_TARGET_DIR/$target/release/fusuma-showcase-mobile"
  fi
fi
' | save $cargo
    ^chmod +x $rustc $cargo
    assert equal $env.LAST_EXIT_CODE 0
    $tmp
}

def invoke [tmp: string, host: string, skip: string = '0'] {
    with-env {
        PATH: ($env.PATH | prepend ($tmp | path join bin))
        RUSTC: ($tmp | path join bin rustc)
        CARGO_BUILD_TARGET: aarch64-unknown-linux-gnu
        CARGO_TARGET_DIR: ($tmp | path join inherited-other-target)
        FAKE_HOST: $host
        FAKE_CARGO_LOG: ($tmp | path join cargo.log)
        FAKE_SKIP_OUTPUT: $skip
    } {
        cd $tmp
        do { ^nu --no-config-file scripts/ci/mobile_sway_build.nu } | complete
    }
}

def 'test Sway build binds fresh output instead of inherited or stale target' [] {
    let tmp = (setup)
    let stale = ($tmp | path join target x86_64-unknown-linux-gnu release fusuma-showcase-mobile)
    mkdir ($stale | path dirname)
    'STALE' | save $stale
    let r = (invoke $tmp x86_64-unknown-linux-gnu)
    assert equal $r.exit_code 0
    let actual = ($tmp | path join target mobile-headless-sway-build x86_64-unknown-linux-gnu release fusuma-showcase-mobile)
    assert equal (open --raw $actual) 'NEW'
    assert equal (open --raw $stale) 'STALE'
    assert not (($tmp | path join inherited-other-target) | path exists)
    let calls = (open --raw ($tmp | path join cargo.log) | lines)
    assert equal ($calls | length) 1
    assert ($calls.0 | str ends-with '--target x86_64-unknown-linux-gnu')
    rm -r $tmp
}

def 'test Sway build rejects wrong host existing directory dangling link and missing output' [] {
    let wrong = (setup)
    let r = (invoke $wrong aarch64-unknown-linux-gnu)
    assert ($r.exit_code != 0)
    assert ($r.stderr | str contains 'x86_64-unknown-linux-gnu compiler host')
    assert not (($wrong | path join cargo.log) | path exists)
    rm -r $wrong
    let old = (setup)
    let target = ($old | path join target mobile-headless-sway-build)
    mkdir $target
    let r = (invoke $old x86_64-unknown-linux-gnu)
    assert ($r.exit_code != 0)
    assert ($r.stderr | str contains 'target directory must be fresh')
    assert not (($old | path join cargo.log) | path exists)
    rm -r $old
    let dangling = (setup)
    let target = ($dangling | path join target mobile-headless-sway-build)
    mkdir ($target | path dirname)
    ^ln -s ($dangling | path join nonexistent) $target
    assert equal $env.LAST_EXIT_CODE 0
    let r = (invoke $dangling x86_64-unknown-linux-gnu)
    assert ($r.exit_code != 0)
    assert ($r.stderr | str contains 'target directory must be fresh')
    assert not (($dangling | path join cargo.log) | path exists)
    rm -r $dangling
    let empty = (setup)
    let r = (invoke $empty x86_64-unknown-linux-gnu '1')
    assert ($r.exit_code != 0)
    assert ($r.stderr | str contains 'executable missing or empty')
    rm -r $empty
    let zero = (setup)
    let r = (invoke $zero x86_64-unknown-linux-gnu '2')
    assert ($r.exit_code != 0)
    assert ($r.stderr | str contains 'executable missing or empty')
    rm -r $zero
}

def main [] { run-tests }

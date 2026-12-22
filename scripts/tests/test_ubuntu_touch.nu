#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ubuntu_touch.nu [valid-display-name assess]

def 'test ubuntu touch: display name cannot escape runtime directory' [] {
    for name in ['' '.' '..' '../wayland-0' '/tmp/wayland-0' 'nested/wayland-0'] {
        assert (not (valid-display-name $name))
    }
    assert (valid-display-name 'wayland-0')
}

def 'test ubuntu touch: prerequisites never claim native compatibility' [] {
    let temp = (mktemp -d)
    assert equal (assess 'macos' $temp 'wayland-0' true).status 'blocked'
    assert equal (assess 'linux' '' 'wayland-0' true).status 'blocked'
    assert equal (assess 'linux' $temp '../outside' true).status 'blocked'
    assert equal (assess 'linux' $temp 'wayland-0' false).status 'blocked'
    let present = (assess 'linux' $temp 'wayland-0' true)
    assert equal $present.status 'blocked'
    assert ($present.reason | str contains 'unverified')
    rm -r $temp
}

def 'test ubuntu touch: actual diagnostic does not launch on this host' [] {
    let script = ($env.CURRENT_FILE | path dirname | path join '..' 'ubuntu_touch.nu')
    let result = (do { ^nu --no-config-file $script } | complete)
    assert ($result.exit_code != 0)
    assert ($result.stderr | str contains 'No package or app was launched')
}

def main [] { run-tests }

#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../mobile/ubuntu_touch_headless.nu [validate-identities regular-artifact verify-artifact]

const GOOD = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'

def 'test Lomiri VM prerequisites require explicit arm64 and full digests' [] {
    validate-identities arm64 $GOOD $GOOD
    assert error {|| validate-identities armhf $GOOD $GOOD }
    assert error {|| validate-identities arm64 '' $GOOD }
    assert error {|| validate-identities arm64 $GOOD 'AAA' }
    assert error {|| validate-identities arm64 ($GOOD | str uppercase) $GOOD }
}

def 'test Lomiri artifact identity rejects absent empty directory and symlink' [] {
    let root = (^mktemp -d | str trim)
    mkdir ($root | path join dir)
    '' | save ($root | path join empty)
    'content' | save ($root | path join image)
    ^ln -s ($root | path join image) ($root | path join link)
    regular-artifact ($root | path join image)
    assert error {|| regular-artifact ($root | path join missing) }
    assert error {|| regular-artifact ($root | path join empty) }
    assert error {|| regular-artifact ($root | path join dir) }
    assert error {|| regular-artifact ($root | path join link) }
    rm -r $root
}

def 'test Lomiri artifact verification rejects wrong and changed bytes' [] {
    let root = (^mktemp -d | str trim)
    let image = ($root | path join image)
    'abc' | save $image
    let hash = (open --raw $image | hash sha256)
    verify-artifact $image $hash
    assert error {|| verify-artifact $image $GOOD }
    'changed' | save --force $image
    assert error {|| verify-artifact $image $hash }
    rm -r $root
}

def 'test Lomiri runtime command cannot pass without guest execution' [] {
    let script = ($env.CURRENT_FILE | path dirname | path join '..' mobile ubuntu_touch_headless.nu | path expand)
    let result = (do { ^nu --no-config-file $script run } | complete)
    assert ($result.exit_code != 0)
    assert ($result.stderr | str contains 'no guest was launched')
}

def main [] { run-tests }

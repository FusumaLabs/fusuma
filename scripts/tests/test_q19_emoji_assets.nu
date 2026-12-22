#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/q19_emoji_assets.nu [inspect-sfnt inspect-asset]

# Minimal synthetic COLR v1: header, one table directory entry and two bytes.
def fake-font [] { 0x[00 01 00 00 00 01 00 00 00 00 00 00 43 4f 4c 52 00 00 00 00 00 00 00 1c 00 00 00 02 00 01] }

def 'test Q19 SFNT: required table and version checked' [] {
    let good = (fake-font)
    let got = (inspect-sfnt $good [COLR] true)
    assert equal $got [{tag: COLR, offset: 28, length: 2}]
    assert error {|| inspect-sfnt $good [COLR CPAL] true }
    assert error {|| inspect-sfnt ($good | bytes at 0..<29) [COLR] true }
    let v0 = ($good | bytes at 0..<29 | bytes add 0x[00])
    assert error {|| inspect-sfnt $v0 [COLR] true }
    let oob = 0x[00 01 00 00 00 01 00 00 00 00 00 00 43 4f 4c 52 00 00 00 00 ff ff ff ff 00 00 00 02 00 01]
    assert error {|| inspect-sfnt $oob [COLR] true }
    let duplicate = 0x[00 01 00 00 00 02 00 00 00 00 00 00 43 4f 4c 52 00 00 00 00 00 00 00 2c 00 00 00 02 43 4f 4c 52 00 00 00 00 00 00 00 2c 00 00 00 02 00 01]
    assert error {|| inspect-sfnt $duplicate [COLR] true }
}

def 'test Q19 asset: pin change and symlink fail' [] {
    let dir = (mktemp -d | path expand --strict)
    try {
        let path = ($dir | path join font.ttf)
        let font = (fake-font)
        $font | save $path
        let result = (do { $font | ^git hash-object --stdin } | complete)
        assert equal $result.exit_code 0
        let pin = {role: colr, bytes: ($font | bytes length), blob: ($result.stdout | str trim), tables: [COLR]}
        let got = (inspect-asset $path $pin)
        assert equal $got.role colr
        assert equal $got.bytes 30
        assert equal ($got.sha256 | str length) 64
        assert error {|| inspect-asset $path ($pin | update blob ('0' | fill -w 40 -c '0')) }
        assert error {|| inspect-asset $path ($pin | update bytes 29) }
        let link = ($dir | path join link.ttf)
        ^ln -s $path $link
        assert error {|| inspect-asset $link $pin }
        0x[01] | save --force $path
        assert error {|| inspect-asset $path $pin }
    } catch {|err|
        rm -r -f $dir
        error make {msg: $err.msg}
    }
    rm -r -f $dir
}

def 'test Q19 CLI: missing asset never passes' [] {
    let script = (path self | path dirname | path join '..' 'ci' 'q19_emoji_assets.nu')
    let fail = (do { ^nu --no-config-file $script verify /absent/cbdt /absent/colr /absent/sbix /absent/ofl /absent/dist /absent/art } | complete)
    assert ($fail.exit_code != 0)
    assert ($fail.stdout | is-empty)
}

def 'test Q19 CLI: malformed and forged receipts fail' [] {
    let dir = (mktemp -d | path expand --strict)
    let path = ($dir | path join receipt.json)
    let script = (path self | path dirname | path join '..' 'ci' 'q19_emoji_assets.nu')
    '{"schema":1,"schema":1}' | save $path
    let duplicate = (do { ^nu --no-config-file $script recheck $path } | complete)
    assert ($duplicate.exit_code != 0)
    '{"schema":1,"outcome":"local-file-identity-only","assets":[],"notices":[]}' | save --force $path
    let forged = (do { ^nu --no-config-file $script recheck $path } | complete)
    assert ($forged.exit_code != 0)
    rm -r -f $dir
}

def main [] { run-tests }

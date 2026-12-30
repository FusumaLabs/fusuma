#!/usr/bin/env nu
# Synthetic ELF header checks only; these files are not runnable executables.
use std/assert
use ../linux-mobile/derivative_manifest.nu [manifest validate_payload]

def rejects [f: closure] { assert (try { do $f | ignore; false } catch { true }) }

def main [] {
    let dir = (mktemp -d)
    let lock = ($dir | path join lock); let source = ($dir | path join source); let deb = ($dir | path join deb)
    'lock' | save $lock; 'archive' | save $source; 'package' | save $deb
    let m = (manifest '1234567890abcdef1234567890abcdef12345678' 1700000000 $lock $source $deb)
    # ELF64 LE, current ident version, ET_DYN, AArch64, current header version, 64-byte ELF header.
    let elf = ('7f454c460201010000000000000000000300b7000100000000000000000000000000000000000000000000000000000000000000400000000000000000000000' | decode hex)
    assert equal ($elf | length) 64
    let payload = ($dir | path join payload); $elf | save $payload
    let out = (validate_payload $m $payload)
    assert equal $out.staged_payload.sha256 ($elf | hash sha256)
    assert equal $out.staged_payload.bytes 64
    assert equal $out.staged_payload.scope 'operator-supplied-header-only-not-bound-to-deb'
    assert equal $out.verification 'unverified-operator-inventory'
    let cli = (do { ^nu --no-config-file scripts/linux-mobile/derivative_manifest.nu --commit '1234567890abcdef1234567890abcdef12345678' --epoch 1700000000 --lockfile $lock --archive $source --package $deb --staged-payload $payload } | complete)
    assert equal $cli.exit_code 0
    assert equal ($cli.stdout | from json | get staged_payload.sha256) $out.staged_payload.sha256
    rejects { validate_payload ($m | update target_intent 'wrong') $payload }
    let executable = ('7f454c460201010000000000000000000200b7000100000000000000000000000000000000000000000000000000000000000000400000000000000000000000' | decode hex)
    $executable | save --force $payload
    assert equal (validate_payload $m $payload).staged_payload.sha256 ($executable | hash sha256)
    for fixture in [
        '00454c460201010000000000000000000300b7000100000000000000000000000000000000000000000000000000000000000000400000000000000000000000'
        '7f454c460201000000000000000000000300b7000100000000000000000000000000000000000000000000000000000000000000400000000000000000000000'
        '7f454c460201010000000000000000000300b7000000000000000000000000000000000000000000000000000000000000000000400000000000000000000000'
        '7f454c460101010000000000000000000300b7000100000000000000000000000000000000000000000000000000000000000000400000000000000000000000'
        '7f454c460202010000000000000000000300b7000100000000000000000000000000000000000000000000000000000000000000400000000000000000000000'
        '7f454c4602010100000000000000000003003e000100000000000000000000000000000000000000000000000000000000000000400000000000000000000000'
        '7f454c460201010000000000000000000100b7000100000000000000000000000000000000000000000000000000000000000000400000000000000000000000'
        '7f454c460201010000000000000000000300b7000100000000000000000000000000000000000000000000000000000000000000340000000000000000000000'
        '7f454c46'
    ] {
        $fixture | decode hex | save --force $payload
        rejects { validate_payload $m $payload }
    }
    rejects { validate_payload $m ($dir | path join absent) }
    ^ln -s $lock ($dir | path join link)
    rejects { validate_payload $m ($dir | path join link) }
    rm -r $dir
    print 'Librem staged ELF header synthetic positive and negative controls passed'
}

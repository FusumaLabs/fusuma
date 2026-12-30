#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../mobile/device_evidence.nu [verify REQUIRED PROFILES]
const COMMIT = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'

def rejected [f: closure] { try { do $f | ignore; false } catch { true } }
def fixture [profile: string] {
    let dir = (mktemp -d)
    let file = ($dir | path join evidence.txt)
    'synthetic-only' | save $file
    let entry = {path: $file, sha256: (open --raw $file | hash sha256)}
    let lock = ($dir | path join Cargo.lock)
    'synthetic-lockfile' | save $lock
    let lockfile = {path: $lock, sha256: (open --raw $lock | hash sha256)}
    let capture = ($dir | path join capture.txt)
    'synthetic-capture' | save $capture
    let evidence = {path: $capture, sha256: (open --raw $capture | hash sha256)}
    let shell = if ($profile | str starts-with 'linux-') { $profile | str substring 6.. } else { 'native' }
    let target = if $profile == 'ios' { 'aarch64-apple-ios' } else { 'synthetic' }
    let cases = ($REQUIRED | each {|name| {name: $name, result: pass, observation: synthetic, evidence: $evidence} })
    {dir: $dir, doc: {schema: 1, commit: $COMMIT, profile: $profile, device: {kind: physical}, model: synthetic, architecture: arm64, os_version: synthetic, shell: $shell, compositor: synthetic, operator: synthetic, executed_at: synthetic, build_command: synthetic, rustc: synthetic, target: $target, renderer: synthetic, distribution: synthetic, binary: $entry, lockfile: $lockfile, scenarios: $cases}}
}
def check [f: record] { verify ($f.doc | to json --raw | into binary) $COMMIT $f.doc.profile }
def 'test mobile: each profile yields only self-reported inventory' [] {
    for p in $PROFILES { let f = (fixture $p); assert equal (check $f).outcome 'complete-self-reported-inventory-unverified'; rm -r $f.dir }
}
def 'test mobile: skipped missing duplicate simulator or wrong identity fails' [] {
    let f = (fixture 'linux-phosh')
    for d in [
        ($f.doc | update device.kind simulator)
        ($f.doc | update shell lomiri)
        ($f.doc | update commit 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb')
        ($f.doc | update scenarios.0.result skipped)
        ($f.doc | update scenarios ($f.doc.scenarios | drop))
        ($f.doc | update scenarios.0.name $f.doc.scenarios.1.name)
        ($f.doc | update scenarios.0.observation '')
    ] { assert (rejected {|| check ($f | update doc $d) }) }
    assert (rejected {|| verify ($f.doc | to json --raw | into binary) $COMMIT linux-plasma })
    rm -r $f.dir
}
def 'test mobile: physical ios rejects simulator and foreign targets' [] {
    let f = (fixture ios)
    let device = ($f | update doc.target aarch64-apple-ios)
    assert equal (check $device).outcome 'complete-self-reported-inventory-unverified'
    for target in [aarch64-apple-ios-sim x86_64-apple-ios aarch64-linux-android aarch64-unknown-linux-gnu] {
        assert (rejected {|| check ($device | update doc.target $target) })
    }
    rm -r $f.dir
}

def 'test mobile: source artifacts cannot masquerade as scenario capture' [] {
    let f = (fixture android)
    assert equal (check $f).outcome 'complete-self-reported-inventory-unverified'
    assert (rejected {|| check ($f | update doc.scenarios.0.evidence $f.doc.binary) })
    let duplicate = ($f.dir | path join duplicate.txt)
    open --raw $f.doc.lockfile.path | save --raw $duplicate
    let copied = {path: $duplicate, sha256: $f.doc.lockfile.sha256}
    assert (rejected {|| check ($f | update doc.scenarios.0.evidence $copied) })
    rm -r $f.dir
}

def 'test mobile: altered missing empty and linked artifacts fail' [] {
    let f = (fixture android)
    let p = $f.doc.binary.path
    'changed' | save --force $p
    assert (rejected {|| check $f })
    rm $p
    assert (rejected {|| check $f })
    '' | save $p
    let d = ($f.doc | update binary.sha256 (open --raw $p | hash sha256))
    assert (rejected {|| check ($f | update doc $d) })
    # Creating symlinks requires elevated privileges on some Windows runners.
    if $nu.os-info.name != 'windows' {
        let target = ($f.dir | path join target.txt)
        'synthetic-only' | save $target
        let link = ($f.dir | path join link.txt)
        ^ln -s $target $link
        let linked = ($f.doc | update binary.path $link)
        assert (rejected {|| check ($f | update doc $linked) })
    }
    rm -r $f.dir
}
def 'test mobile: duplicate JSON keys are rejected' [] {
    assert (rejected {|| verify ('{"schema":1,"schema":1}' | into binary) $COMMIT android })
}
def main [] { run-tests }

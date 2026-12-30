#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../mobile/linux_device_matrix.nu [verify-matrix TARGETS]
use ../mobile/device_evidence.nu [REQUIRED]

const COMMIT = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'
def rejected [f: closure] { try { do $f | ignore; false } catch { true } }

def fixture [] {
    let dir = (mktemp -d | path expand --no-symlink)
    let file = ($dir | path join artifact.txt)
    'synthetic-only' | save $file
    let hash = (open --raw $file | hash sha256)
    let artifact = {path: $file, sha256: $hash}
    let capture = ($dir | path join capture.txt)
    'synthetic-capture' | save $capture
    let evidence = {path: $capture, sha256: (open --raw $capture | hash sha256)}
    let cases = ($REQUIRED | each {|name| {name: $name, result: pass, observation: synthetic, evidence: $evidence} })
    let entries = ($TARGETS | each {|target|
        let model = if $target.id == 'pureos-librem5-phosh' { 'Librem 5' } else { $'synthetic-($target.id)' }
        let path = ($dir | path join $'($target.id).json')
        {schema: 1, commit: $COMMIT, profile: $target.profile, device: {kind: physical}, model: $model, architecture: aarch64, os_version: synthetic, shell: ($target.profile | str substring 6..), compositor: synthetic, operator: synthetic, executed_at: synthetic, build_command: synthetic, rustc: synthetic, target: synthetic, renderer: synthetic, distribution: $target.distribution, binary: $artifact, lockfile: $artifact, scenarios: $cases} | to json --raw | save $path
        {id: $target.id, model: $model, architecture: aarch64, binary_sha256: $hash, receipt: $path}
    })
    {dir: $dir, doc: {schema: 1, targets: $entries}, hash: $hash}
}
def check [f: record] { verify-matrix $f.doc $COMMIT $f.hash }

def 'test Linux matrix: all named targets remain unverified' [] {
    let f = (fixture)
    let result = (check $f)
    assert equal $result.outcome 'complete-self-reported-linux-matrix-unverified'
    assert equal ($result.targets | length) 5
    rm -r $f.dir
}

def 'test Linux matrix: missing duplicated and mismatched expectations fail' [] {
    let f = (fixture)
    for doc in [
        ($f.doc | update targets ($f.doc.targets | drop))
        ($f.doc | update targets.0.id $f.doc.targets.1.id)
        ($f.doc | update targets.0.receipt $f.doc.targets.1.receipt)
        ($f.doc | update targets.0.binary_sha256 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb')
        ($f.doc | update targets.0.model 'wrong device')
        ($f.doc | update targets.0.architecture x86_64)
        ($f.doc | update targets.1.model 'some other PureOS device')
    ] { assert (rejected {|| check ($f | update doc $doc) }) }
    assert (rejected {|| verify-matrix $f.doc 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb' $f.hash })
    assert (rejected {|| verify-matrix $f.doc $COMMIT 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb' })
    rm -r $f.dir
}

def 'test Linux matrix: wrong distribution shell or incomplete scenario fail' [] {
    let f = (fixture)
    let path = $f.doc.targets.0.receipt
    let original = (open $path)
    for doc in [
        ($original | update distribution PureOS)
        ($original | update shell sway)
        ($original | update device.kind simulator)
        ($original | update scenarios.0.result skipped)
        ($original | update scenarios.0.evidence $original.binary)
        ($original | update lockfile.sha256 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb')
    ] {
        $doc | to json --raw | save --force $path
        assert (rejected {|| check $f })
    }
    rm -r $f.dir
}

def 'test Linux matrix: altered artifacts and duplicate JSON fail' [] {
    let f = (fixture)
    let path = $f.doc.targets.0.receipt
    let original = (open --raw $path)
    '{"schema":1,"schema":1}' | save --force $path
    assert (rejected {|| check $f })
    $original | save --force --raw $path
    'changed' | save --force ($f.dir | path join artifact.txt)
    assert (rejected {|| check $f })
    rm -r $f.dir
}

def 'test Linux matrix: CLI reads independent expectation file' [] {
    let f = (fixture)
    let path = ($f.dir | path join expected.json)
    $f.doc | to json --raw | save $path
    let run = (do { ^nu --no-config-file scripts/mobile/linux_device_matrix.nu $path $COMMIT $f.hash } | complete)
    assert equal $run.exit_code 0
    assert equal ($run.stdout | from json | get outcome) 'complete-self-reported-linux-matrix-unverified'
    let bad = (do { ^nu --no-config-file scripts/mobile/linux_device_matrix.nu $path $COMMIT 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb' } | complete)
    assert ($bad.exit_code != 0)
    rm -r $f.dir
}

def main [] { run-tests }

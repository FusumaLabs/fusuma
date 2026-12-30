#!/usr/bin/env nu
# Offline evidence inventory only. It cannot authenticate device, operator or captures.
use ../registry/receipt.nu [strict-json]

export const PROFILES = ['android' 'ios' 'linux-phosh' 'linux-plasma' 'linux-sxmo' 'linux-lomiri']
export const REQUIRED = [
    'launch-present' 'touch-scroll' 'focus-keyboard' 'ime-compose-commit-cancel'
    'safe-area-keyboard-insets' 'rotation-resize' 'background-resume' 'surface-recreate'
    'back-navigation' 'clipboard' 'screen-reader' 'reduced-motion' 'renderer-diagnostics'
    'clean-exit-relaunch'
]

def text [value: any, label: string] {
    if ($value | describe) != 'string' or ($value | str trim | is-empty) { error make {msg: $'missing ($label)'} }
}

def bytes [path: string] {
    if ($path | path expand --no-symlink) != $path { error make {msg: 'artifact path must be absolute'} }
    let e = (ls --all --directory $path | first)
    if $e.type != 'file' { error make {msg: 'artifact must be a regular file, not a symlink'} }
    let data = (open --raw $path | into binary)
    if ($data | bytes length) == 0 { error make {msg: 'artifact is empty'} }
    $data
}

def artifact [value: any] {
    if ($value | describe) !~ '^record' { error make {msg: 'artifact must be a record'} }
    let path = ($value | get -o path)
    let sha = ($value | get -o sha256)
    text $path 'artifact path'
    if ($sha | describe) != 'string' or not ($sha =~ '^[0-9a-f]{64}$') { error make {msg: 'invalid artifact sha256'} }
    if ((bytes $path | hash sha256) != $sha) { error make {msg: 'artifact sha256 mismatch'} }
}

# Verifies local file identity and completeness, not device execution or trustworthiness.
export def verify [receipt_bytes: binary, expected_commit: string, expected_profile: string] {
    if not ($expected_commit =~ '^[0-9a-f]{40}$') { error make {msg: 'expected full commit required'} }
    if $expected_profile not-in $PROFILES { error make {msg: 'unknown expected mobile profile'} }
    let r = (strict-json $receipt_bytes).value
    if ($r | get -o schema) != 1 or ($r | get -o commit) != $expected_commit or ($r | get -o profile) != $expected_profile { error make {msg: 'receipt identity mismatch'} }
    if ($r | get -o device.kind) != 'physical' { error make {msg: 'physical device required'} }
    for key in [model architecture os_version shell compositor operator executed_at build_command rustc target renderer] {
        text ($r | get -o $key) $key
    }
    # This project builds physical iOS devices with this Rust target; simulator
    # targets cannot substantiate a receipt that claims a physical device.
    if $expected_profile == 'ios' and $r.target != 'aarch64-apple-ios' {
        error make {msg: 'physical iOS receipt requires aarch64-apple-ios target'}
    }
    if ($expected_profile | str starts-with 'linux-') {
        let shell = ($expected_profile | str substring 6..)
        if ($r.shell | str lowercase) != $shell { error make {msg: 'shell does not match profile'} }
        text ($r | get -o distribution) 'distribution'
    }
    artifact ($r | get -o binary)
    artifact ($r | get -o lockfile)
    let scenarios = ($r | get -o scenarios)
    if ($scenarios | describe) !~ '^(list|table)' or ($scenarios | length) != ($REQUIRED | length) { error make {msg: 'all required scenarios must be present'} }
    let names = ($scenarios | each {|s| $s | get -o name })
    if ($names | sort) != ($REQUIRED | sort) { error make {msg: 'missing, duplicate or unknown scenario'} }
    for s in $scenarios {
        if ($s | get -o result) != 'pass' { error make {msg: $'scenario not passed: ($s.name)'} }
        text ($s | get -o observation) 'scenario observation'
        let evidence = ($s | get -o evidence)
        artifact $evidence
        if $evidence.sha256 in [$r.binary.sha256 $r.lockfile.sha256] {
            error make {msg: 'scenario evidence must not be identical to the binary or lockfile'}
        }
    }
    {outcome: 'complete-self-reported-inventory-unverified', profile: $expected_profile, commit: $expected_commit, scenarios: ($REQUIRED | length), limitation: 'not proof of physical execution, correct pixels, accessibility, or release acceptance'}
}

export def main [receipt: path, expected_commit: string, expected_profile: string] {
    verify (bytes ($receipt | path expand)) $expected_commit $expected_profile | to json
}

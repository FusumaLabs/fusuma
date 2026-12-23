#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/kani_tsubo.nu [guard require-verdict]

const ROOT = (path self | path dirname | path join '..' '..')

def 'test kani: exact tracked source required' [] {
    let sha = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'
    guard $sha $sha ''
    assert error {|| guard 'main' $sha '' }
    assert error {|| guard $sha 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb' '' }
    assert error {|| guard $sha $sha ' M crates/tsubo/src/wrap.rs' }
}

def 'test kani: success needs both successful process and verifier verdict' [] {
    require-verdict {exit_code: 0, stdout: 'VERIFICATION:- SUCCESSFUL'}
    assert error {|| require-verdict {exit_code: 1, stdout: 'VERIFICATION:- SUCCESSFUL'} }
    assert error {|| require-verdict {exit_code: 0, stdout: 'harness skipped'} }
    assert error {|| require-verdict {exit_code: 0, stdout: 'VERIFICATION:- FAILED'} }
}

def 'test kani: hosted pin and unavailable forge explicit' [] {
    let w = (open --raw ($ROOT | path join '.github' 'workflows' 'kani-tsubo.yml'))
    let g = (open --raw ($ROOT | path join '.gitea' 'workflows' 'kani-tsubo.yml'))
    let s = (open --raw ($ROOT | path join 'scripts' 'ci' 'kani_tsubo.nu'))
    let proof = (open --raw ($ROOT | path join 'crates' 'tsubo' 'src' 'kani_definite_fill.rs'))
    assert ($w | str contains 'runs-on: ubuntu-24.04')
    assert ($w | str contains 'cargo install --locked --version 0.63.0 kani-verifier')
    assert ($w | str contains 'ref: ${{ github.sha }}')
    assert ($w | str contains 'cargo fetch --locked')
    assert ($g | str contains 'ENVIRONMENT UNAVAILABLE')
    assert ($s | str contains '--harness tsubo_definite_fill_conservation')
    assert ($proof | str contains 'super::distribute_definite_fill')
}

def main [] { run-tests }

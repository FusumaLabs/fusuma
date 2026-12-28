#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/chromium_grid.nu [guard modes require-one-test]

const ROOT = (path self | path dirname | path join '..' '..')

def 'test grid CI: exact source and clean tracked tree required' [] {
    let sha = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'
    guard $sha $sha ''
    assert error {|| guard 'main' $sha '' }
    assert error {|| guard $sha 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb' '' }
    assert error {|| guard $sha $sha ' M crates/tsubo/src/wrap.rs' }
}

def 'test grid CI: both storage modes and named replay required' [] {
    assert equal (modes | get features) ['box-model' 'box-model,alloc']
    require-one-test {exit_code: 0, stdout: 'test result: ok. 1 passed; 0 failed; 0 ignored;'} 'fixture'
    assert error {|| require-one-test {exit_code: 0, stdout: 'test result: ok. 0 passed; 0 failed;'} 'fixture' }
    assert error {|| require-one-test {exit_code: 1, stdout: 'test result: ok. 1 passed; 0 failed;'} 'fixture' }
    assert error {|| require-one-test {exit_code: 0, stdout: 'test result: ok. 2 passed; 0 failed;'} 'fixture' }
}

def 'test grid CI: capture entrypoint rejects wrong revision before browser' [] {
    let driver = ($ROOT | path join 'scripts' 'layout-browser' 'grid-capture.nu')
    let manifest = ($ROOT | path join 'scripts' 'layout-browser' 'grid-intrinsic.json')
    let result = (do { ^nu $driver capture $manifest /tmp/fusuma-grid-never-used /missing /missing 2.0 host bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb } | complete)
    assert ($result.exit_code != 0)
    assert ($result.stderr | str contains 'source revision mismatch')
    assert (not ($result.stderr | str contains 'only run during parse-time'))
    assert (not ('/tmp/fusuma-grid-never-used' | path exists))
}

def 'test grid CI: hosted routing capture and unavailable forge stay explicit' [] {
    let w = (open --raw ($ROOT | path join '.github' 'workflows' 'chromium-grid.yml'))
    let g = (open --raw ($ROOT | path join '.gitea' 'workflows' 'chromium-grid.yml'))
    let oracle = (open --raw ($ROOT | path join '.github' 'workflows' 'oracle.yml'))
    let s = (open --raw ($ROOT | path join 'scripts' 'ci' 'chromium_grid.nu'))
    assert ($w | str contains 'runs-on: ubuntu-24.04')
    assert (not ($w | str contains 'self-hosted'))
    assert ($w | str contains 'ref: ${{ github.sha }}')
    assert ($w | str contains 'cargo fetch --locked')
    assert ($w | str contains '/opt/google/chrome/chrome /usr/bin/timeout')
    assert ($w | str contains 'if: always()')
    assert ($s | str contains 'compare-both')
    assert ($s | str contains '--no-default-features --features $mode.features')
    assert ($s | str contains '--test astra_intrinsic_grid_oracle')
    assert ($s | str contains 'ENVIRONMENT UNAVAILABLE')
    assert ($g | str contains 'ENVIRONMENT UNAVAILABLE')
    assert ($oracle | str contains "github.event_name == 'schedule' || (github.event_name == 'workflow_dispatch' && inputs.chromium_sha != '')")
    assert ($oracle | str contains 'expected_sha: ${{ inputs.chromium_sha || github.sha }}')
    assert (not ($w | str contains '--no-sandbox'))
}

def main [] { run-tests }

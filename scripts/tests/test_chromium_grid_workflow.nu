#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/chromium_grid.nu [guard modes require-one-test]
use ../layout-browser/percent-column-capture.nu observation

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
    let s = (open --raw ($ROOT | path join 'scripts' 'ci' 'chromium_grid.nu'))
    assert ($w | str contains 'runs-on: ubuntu-24.04')
    assert (not ($w | str contains 'self-hosted'))
    assert ($w | str contains 'ref: ${{ github.sha }}')
    assert ($w | str contains 'cargo fetch --locked')
    assert ($w | str contains '/opt/google/chrome/chrome /usr/bin/timeout')
    assert ($w | str contains 'if: always()')
    assert ($w | str contains 'percent-column-capture.nu')
    assert ($w | str contains 'chromium-column-${{ github.sha }}-${{ github.run_attempt }}')
    assert ($w | str contains '${{ env.COLUMN_OUTPUT }}/browser.json')
    assert ($w | str contains '${{ env.COLUMN_OUTPUT }}/provenance.json')
    assert ($s | str contains 'compare-both')
    assert ($s | str contains '--no-default-features --features $mode.features')
    assert ($s | str contains '--test astra_intrinsic_grid_oracle')
    assert ($s | str contains 'ENVIRONMENT UNAVAILABLE')
    assert ($g | str contains 'ENVIRONMENT UNAVAILABLE')
    assert (not ($w | str contains '--no-sandbox'))
}

def 'test column observation: wrong SHA fails before browser access' [] {
    let driver = ($ROOT | path join 'scripts' 'layout-browser' 'percent-column-capture.nu')
    let result = (do { ^nu $driver bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb /tmp/fusuma-column-never-used /missing /missing } | complete)
    assert ($result.exit_code != 0)
    assert ($result.stderr | str contains 'expected full checkout SHA must equal HEAD')
    assert (not ('/tmp/fusuma-column-never-used' | path exists))
}

def 'test column observation: complete cases are recorded without asserting parity' [] {
    let good = {schema: 1, device_pixel_ratio: 2, user_agent: 'test Chrome', cases: [
        {id: definite, parent: [100 100], children: [[0 0 20 50] [0 50 20 50]]}
        {id: indefinite, parent: [100 0], children: [[0 0 20 0] [0 0 20 0]]}
    ]}
    let dom = {|v| $'<pre id="result" data-state="done">($v | to json -r)</pre>' }
    let raw = (observation (do $dom $good) 2.0 | from json)
    assert equal ($raw.cases.0.children.1) [0 50 20 50]
    assert error {|| observation (do $dom ($good | update cases.1.id definite)) 2.0 }
    assert error {|| observation (do $dom ($good | update cases.0.children [[0 0 20 50]])) 2.0 }
    assert error {|| observation (do $dom ($good | update cases.0.children.0 [0 0 20])) 2.0 }
    assert error {|| observation (do $dom $good) 1.0 }
    assert error {|| observation '<pre id="result" data-state="pending"></pre>' 2.0 }
}

def main [] { run-tests }

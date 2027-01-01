#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../layout-browser/auto-fit-capture.nu verify
const ROOT = (path self | path dirname | path join '..' '..')

def sample [] {
    {ua: 'Mozilla/5.0 HeadlessChrome/159', devicePixelRatio: 1, cases: [
        {id: empty, width: 320, tracks: '0px 0px 0px', children: []}
        {id: one, width: 320, tracks: '320px 0px 0px', children: [{x: 0, width: 320}]}
        {id: two, width: 320, tracks: '155px 155px 0px', children: [{x: 0, width: 155} {x: 165, width: 155}]}
        {id: four, width: 320, tracks: '100px 100px 100px', children: [{x: 0, width: 100} {x: 110, width: 100} {x: 220, width: 100} {x: 0, width: 100}]}
        {id: fill, width: 320, tracks: '100px 100px 100px', children: [{x: 0, width: 100} {x: 110, width: 100}]}
    ]}
}
def dom [value: record] { $'<pre id="result" data-state="done">($value | to json -r)</pre>' }
def counts [] { {empty: 0, one: 1, two: 2, four: 3, fill: 3} }

def 'test auto fit: compares counts and independent browser geometry' [] {
    let good = (sample)
    let rust = (counts)
    verify (dom $good) $rust | ignore
    assert error {|| verify '<pre id="result" data-state="waiting"></pre>' $rust }
    assert error {|| verify $'((dom $good))((dom $good))' $rust }
    assert error {|| verify (dom ($good | update ua 'Chrome/159')) $rust }
    assert error {|| verify (dom ($good | update devicePixelRatio 2)) $rust }
    assert error {|| verify (dom ($good | update cases [])) $rust }
    assert error {|| verify (dom ($good | update cases.2.id fill)) $rust }
    assert error {|| verify (dom ($good | update cases.2.tracks '100px 100px 100px')) $rust }
    assert error {|| verify (dom ($good | update cases.2.children.1.x 166)) $rust }
    assert error {|| verify (dom ($good | update cases.0.width 321)) $rust }
    assert error {|| verify (dom $good) ($rust | update two 3) }
    assert error {|| verify (dom $good) ($rust | reject empty) }
}

def 'test auto fit: rejects wrong revision before using browser' [] {
    let driver = ($ROOT | path join 'scripts/layout-browser/auto-fit-capture.nu')
    let result = (do { ^nu $driver not-a-sha /tmp/fusuma-auto-fit-never-used /missing /missing } | complete)
    assert ($result.exit_code != 0)
    assert ($result.stderr | str contains 'exact clean tracked revision required')
    assert (not ('/tmp/fusuma-auto-fit-never-used' | path exists))
}

def 'test auto fit: workflow routes capture and preserves evidence' [] {
    let workflow = (open --raw ($ROOT | path join '.github/workflows/chromium-grid.yml'))
    assert ($workflow | str contains 'auto-fit-capture.nu')
    assert ($workflow | str contains 'test_auto_fit_capture.nu')
    assert ($workflow | str contains '${{ env.AUTO_FIT_OUTPUT }}/tsubo.json')
    assert ($workflow | str contains '${{ env.AUTO_FIT_OUTPUT }}/dom.html')
}

def main [] { run-tests }

#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../layout-browser/intrinsic-minmax-capture.nu verify
const ROOT = (path self | path dirname | path join '..' '..')

def sample [] {
    {ua: 'Mozilla/5.0 HeadlessChrome/159', devicePixelRatio: 1, cases: [
        {id: separate, width: 110, tracks: '100px 10px', children: [80 10]}
        {id: spanning, width: 150, tracks: '100px 50px', children: [150]}
        {id: auto-separate, width: 190, tracks: '80px 100px 10px', children: [80 0 10]}
        {id: auto-multi, width: 225, tracks: '80px 100px 15px 30px', children: [80 0 10 30]}
        {id: auto-flex-span, width: 270, tracks: '80px 100px 30px 60px', children: [80 0 90]}
        {id: auto-nonflex-span, width: 275, tracks: '130px 100px 15px 30px', children: [80 0 10 30 150]}
    ]}
}
def dom [value: record] { $'<pre id="result" data-state="done">($value | to json -r)</pre>' }
def tsubo [] { {separate: [100 10], spanning: [100 50], auto-separate: [80 100 10], auto-multi: [80 100 15 30], auto-flex-span: [80 100 30 60], auto-nonflex-span: [130 100 15 30]} }

def 'test intrinsic minmax: compares real track data and fails closed' [] {
    let good = (sample)
    let rust = (tsubo)
    verify (dom $good) $rust | ignore
    assert error {|| verify '<pre id="result" data-state="waiting"></pre>' $rust }
    assert error {|| verify $'((dom $good))((dom $good))' $rust }
    assert error {|| verify (dom ($good | update ua 'Chrome/159')) $rust }
    assert error {|| verify (dom ($good | update devicePixelRatio 2)) $rust }
    assert error {|| verify (dom ($good | update cases [])) $rust }
    assert error {|| verify (dom ($good | update cases.1.id separate)) $rust }
    assert error {|| verify (dom ($good | update cases.0.tracks '20px 10px')) $rust }
    assert error {|| verify (dom ($good | update cases.1.tracks '100px 50px 0px')) $rust }
    assert error {|| verify (dom ($good | update cases.0.width 111)) $rust }
    assert error {|| verify (dom ($good | update cases.0.children [81 10])) $rust }
    assert error {|| verify (dom $good) ($rust | update separate [20 10]) }
    assert error {|| verify (dom $good) ($rust | reject spanning) }
    assert error {|| verify (dom ($good | update cases.2.tracks '80px 20px 10px')) $rust }
    assert error {|| verify (dom $good) ($rust | update auto-separate [80 20 10]) }
    assert error {|| verify (dom ($good | update cases.3.tracks '80px 100px 10px 30px')) $rust }
    assert error {|| verify (dom $good) ($rust | update auto-multi [80 20 10 30]) }
    assert error {|| verify (dom ($good | update cases.4.tracks '80px 20px 30px 60px')) $rust }
    assert error {|| verify (dom $good) ($rust | update auto-flex-span [80 20 0 0]) }
    assert error {|| verify (dom ($good | update cases.5.tracks '130px 20px 10px 30px')) $rust }
    assert error {|| verify (dom $good) ($rust | update auto-nonflex-span [130 20 10 30]) }
}

def 'test intrinsic minmax: wrong revision fails before browser access' [] {
    let driver = ($ROOT | path join 'scripts/layout-browser/intrinsic-minmax-capture.nu')
    let result = (do { ^nu $driver not-a-sha /tmp/fusuma-minmax-never-used /missing /missing } | complete)
    assert ($result.exit_code != 0)
    assert ($result.stderr | str contains 'exact clean tracked revision required')
    assert (not ('/tmp/fusuma-minmax-never-used' | path exists))
}

def 'test intrinsic minmax: workflow routes capture and preserves failures' [] {
    let workflow = (open --raw ($ROOT | path join '.github/workflows/chromium-grid.yml'))
    let forge = (open --raw ($ROOT | path join '.gitea/workflows/chromium-grid.yml'))
    assert ($workflow | str contains 'intrinsic-minmax-capture.nu')
    assert ($workflow | str contains 'test_intrinsic_minmax_capture.nu')
    assert ($workflow | str contains '${{ env.MINMAX_OUTPUT }}/tsubo.json')
    assert ($workflow | str contains '${{ env.MINMAX_OUTPUT }}/dom.html')
    assert ($forge | str contains 'ENVIRONMENT UNAVAILABLE')
    assert (not ($workflow | str contains '--no-sandbox'))
}

def main [] { run-tests }

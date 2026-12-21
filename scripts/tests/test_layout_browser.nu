#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../layout-browser/driver.nu [manifest generated capture compare validate-records]

const ROOT = (path self | path dirname | path join '..' 'layout-browser')
const ORIGINAL = ($ROOT | path join 'fixtures.json')
const EXPANDED = ($ROOT | path join 'fixtures-expanded.json')
const PROVENANCE = ($ROOT | path join 'captures' 'chrome-154-provenance.json')

def 'test layout-browser: original capture shape and hashes' [] {
    let c = (capture $ORIGINAL $PROVENANCE)
    assert equal ($c.manifest.cases | length) 10
    assert equal ($c.browser.cases | length) 10
    assert equal $c.browser.device_pixel_ratio 2
    assert equal ($c.browser.cases | get rects | each {|r| $r | length} | math sum) 33
    assert equal ($c.tsv | hash sha256) $c.provenance.generated_tsv_sha256
}

def 'test layout-browser: expanded is distinct and lacks capture' [] {
    let orig = (manifest $ORIGINAL); let expanded = (manifest $EXPANDED)
    assert equal ($expanded.cases | first 10) $orig.cases
    assert equal ($expanded.cases | length) 20
    assert error {|| capture $EXPANDED $PROVENANCE }
    assert error {|| capture $EXPANDED ($ROOT | path join 'captures' 'not-captured.json') }
}

def 'test layout-browser: missing and stale capture CLI is explicitly unverified' [] {
    let driver = ($ROOT | path join 'driver.nu')
    let stale = (do { ^nu $driver capture-check $EXPANDED $PROVENANCE } | complete)
    assert ($stale.exit_code != 0)
    assert ($stale.stderr | str contains 'UNVERIFIED')
    assert ($stale.stderr | str contains 'manifest hash mismatch')
    let missing = (do { ^nu $driver capture-check $EXPANDED ($ROOT | path join 'captures' 'not-captured.json') } | complete)
    assert ($missing.exit_code != 0)
    assert ($missing.stderr | str contains 'UNVERIFIED')
    assert ($missing.stderr | str contains 'capture provenance absent')
}

def 'test layout-browser: capture values independently calculated' [] {
    let c = (capture $ORIGINAL $PROVENANCE)
    let data = $c.browser.cases
    assert equal ($data | where id == 'percent_12_5' | get 0.rects) [[0 0 200 80] [0 0 25 20] [25 0 50 20]]
    assert equal ($data | where id == 'row_fixed' | get 0.rects) [[0 0 200 60] [0 0 30 20] [33 0 40 20] [76 0 50 20]]
    assert equal ($data | where id == 'wrap_gap' | get 0.rects) [[0 0 100 100] [0 0 45 20] [49 0 45 20] [0 24 45 20]]
}

def 'test layout-browser: generated fixture hashes and precision' [] {
    let c = (capture $ORIGINAL $PROVENANCE)
    let g = (generated $c.manifest)
    assert equal ($g.html | hash sha256) $c.provenance.generated_html_sha256
    assert ($g.tsv | str contains "child\tpc:3333\t20")
    let expanded = (generated (manifest $EXPANDED))
    assert ($expanded.tsv | str contains "case\tpercent_0_01\t200\t60\t0\t0\nchild\tpc:1\t20\t0\t0\t0\nchild\tpx:50\t20\t0\t0\t0\nend\n")
    assert ($expanded.tsv | str contains "case\tpercent_99_99\t200\t60\t0\t0\nchild\tpc:9999\t20\t0\t0\t0\nend\n")
    assert ($expanded.tsv | str contains "case\tpercent_half_down\t200\t60\t0\t0\nchild\tpc:24\t20\t0\t0\t0\nchild\tpx:50\t20\t0\t0\t0\nend\n")
    assert ($expanded.tsv | str contains "case\tpercent_half_up\t200\t60\t0\t0\nchild\tpc:25\t20\t0\t0\t0\nchild\tpx:50\t20\t0\t0\t0\nend\n")
}

def 'test layout-browser: exact walks and browser tolerance differ' [] {
    let c = (capture $ORIGINAL $PROVENANCE); let b = $c.browser
    let equal = {schema: 1, cases: $b.cases}
    let walks = {feature_mode: 'box-model', cases_tsv: $c.tsv, toolkit: $equal, tsubo: $equal}
    assert equal (compare $c.manifest $b $walks 'box-model' $c.tsv) []
    let changed = ($walks | update toolkit.cases.0.rects.0.0 1)
    let d = (compare $c.manifest $b $changed 'box-model' $c.tsv)
    assert equal ($d | length) 1
    assert equal $d.0.walk 'walks'
    let changed = ($walks | update toolkit.cases.0.rects.0.0 2)
    let d = (compare $c.manifest $b $changed 'box-model' $c.tsv)
    assert equal ($d | get walk) [walks toolkit]
    assert error {|| compare $c.manifest $b $walks 'box-model,alloc' $c.tsv }
    assert error {|| compare $c.manifest $b $walks 'box-model' 'stale' }
}

def 'test layout-browser: malformed outputs rejected' [] {
    let c = (capture $ORIGINAL $PROVENANCE); let b = $c.browser
    let missing = ($b | update cases ($b.cases | skip 1))
    assert error {|| validate-records $c.manifest $missing 'browser' }
    let bad = ($b | update cases.0.rects.0.0 'oops')
    assert error {|| validate-records $c.manifest $bad 'browser' }
    let missingrect = ($b | update cases.0.rects ($b.cases.0.rects | skip 1))
    assert error {|| validate-records $c.manifest $missingrect 'browser' }
}

def main [] { run-tests }

#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../layout-browser/grid-intrinsic.nu [manifest validate-manifest generated capture grid-compare]
const ROOT = (path self | path dirname | path join '..' 'layout-browser')
const MANIFEST = ($ROOT | path join 'grid-intrinsic.json')
const OLD = ($ROOT | path join 'captures' 'chrome-154-provenance.json')

def synthetic [m: record] {
    {schema: 1, cases: ($m.cases | each {|c| {id: $c.id, rects: [[0 0 200 100] [0 0 100 10] [0 0 60 10]]} })}
}
def 'test grid browser: cases are generated but not captured' [] {
    let m = (manifest $MANIFEST)
    let g = (generated $m)
    assert equal ($m.cases | length) 10
    assert ($g.tsv | str contains "partial_weighted\t20\t2\t1\t80\t0\t0\t0\t2\t0\n")
    assert ($g.tsv | str contains "full_auto_tail\t20\t1\t1\t90\t2\t0\t0\t3\t1\n")
    assert ($g.html | str contains 'minmax(0,')
    assert (not ($g.html | str contains '__CASES__'))
    assert error {|| capture $MANIFEST $OLD }
    assert error {|| capture $MANIFEST ($ROOT | path join 'captures' 'missing-grid.json') }
}
def 'test grid browser: span and auto inputs are bounded and emitted' [] {
    let m = (manifest $MANIFEST)
    let g = (generated $m)
    assert ($g.html | str contains "gridColumn:`span ${c.span}`")
    assert ($g.html | str contains "c.last_auto ? 'auto'")
    assert error {|| validate-manifest ($m | update cases.0.span 0) }
    assert error {|| validate-manifest ($m | update cases.0.span 4) }
    assert error {|| validate-manifest ($m | update cases.0.last_auto 2) }
    assert error {|| validate-manifest ($m | update cases.0.fr1 0) }
    assert error {|| validate-manifest ($m | update cases.0.fr2 0) }
}
def 'test grid browser: comparator rejects stale inputs and mismatched walks' [] {
    let m = (manifest $MANIFEST); let tsv = (generated $m).tsv; let b = (synthetic $m)
    let walks = {feature_mode: 'box-model', cases_tsv: $tsv, toolkit: $b, tsubo: $b}
    assert equal (grid-compare $m $b $walks 'box-model' $tsv) []
    assert error {|| grid-compare $m $b $walks 'box-model,alloc' $tsv }
    assert error {|| grid-compare $m $b ($walks | update cases_tsv 'stale') 'box-model' $tsv }
    let changed = ($walks | update toolkit.cases.0.rects.1.2 101)
    let diffs = (grid-compare $m $b $changed 'box-model' $tsv)
    assert equal ($diffs | length) 1
    assert equal $diffs.0.comparison 'toolkit_vs_tsubo'
    let bad_browser = ($b | update cases.0.rects.1.2 103)
    assert equal ((grid-compare $m $bad_browser $walks 'box-model' $tsv) | length) 2
    let duplicate = ($b | update cases.0.id $b.cases.1.id)
    assert error {|| grid-compare $m $duplicate $walks 'box-model' $tsv }
}

def main [] { run-tests }

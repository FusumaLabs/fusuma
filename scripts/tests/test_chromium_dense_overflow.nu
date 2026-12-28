#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/chromium_dense_overflow.nu [validate validate-wide generated differences]
const ROOT = (path self | path dirname | path join '..' '..')

def fake [m: record] {
    {schema: 1, cases: ($m.cases | each {|c| {id: $c.id, rects: (0..(($c.spans | length) + 1) | each { [0 0 10 10] })} })}
}
def 'test dense overflow: generated cases and bounded inputs' [] {
    let m = (validate (open ($ROOT | path join scripts layout-browser dense-overflow.json)))
    let g = (generated $m)
    assert equal ($m.cases | length) 87
    for cols in 2..8 {
        for gap in [0 3 10] {
            for width in [11 79 137 200] {
                assert ($'dense_($cols)_($gap)_($width)' in ($m.cases | get id))
            }
        }
    }
    assert ($g.tsv | str contains "overflow_backfill\t3\t120\t10\t0\t2,2,1,1,2,1,1\n")
    assert ($g.html | str contains 'grid-auto-flow:row dense')
    assert (not ($g.html | str contains '__CASES__'))
    assert error {|| validate ($m | update cases.0.spans.0 4) }
    assert error {|| validate ($m | update cases.0.cols 17) }
    assert error {|| validate ($m | update cases.0.id $m.cases.1.id) }
    assert error {|| validate ($m | upsert cases.0.column_dense true) }
}
def 'test dense wide pilot: bounded comparable inputs' [] {
    let m = (validate-wide (open ($ROOT | path join scripts layout-browser dense-wide.json)))
    assert equal ($m.cases | get cols) [9 12 16]
    assert ($m.cases | all {|c| $c.spans | all {|span| $span <= 15} })
    assert error {|| validate-wide ($m | update cases.2.spans.4 16) }
    assert error {|| validate-wide ($m | update cases.0.width 143) }
    assert error {|| validate-wide ($m | update cases.0.width 6 | update cases.0.gap 3) }
    assert error {|| validate-wide ($m | update cases.0.cols 8) }
}
def 'test dense overflow: compare all coordinates and reject incomplete data' [] {
    let m = (validate (open ($ROOT | path join scripts layout-browser dense-overflow.json)))
    let b = (fake $m)
    let w = {schema: 1, toolkit: $b, tsubo: $b, unindexed: $b}
    assert equal (differences $m $b $w) []
    assert error {|| differences $m ($b | update cases.0.id $m.cases.1.id) $w }
    assert error {|| differences $m ($b | update cases.0.rects ($b.cases.0.rects | drop)) $w }
    assert error {|| differences $m $b ($w | reject unindexed) }
    let differing = ($w | update unindexed.cases.0.rects.2.0 1)
    assert equal ((differences $m $b $differing) | length) 1
    let beyond = ($b | update cases.0.rects.3.2 12)
    assert equal ((differences $m $beyond $w) | length) 3
}
def 'test dense overflow: manual workflow opt-in preserves normal route' [] {
    let wf = (open --raw ($ROOT | path join .github workflows chromium-grid.yml))
    assert ($wf | str contains 'dense_overflow:')
    assert ($wf | str contains 'scripts/ci/chromium_dense_overflow.nu')
    assert ($wf | str contains "github.event_name == 'workflow_call' || (github.event_name == 'workflow_dispatch' && inputs.dense_overflow)")
    assert ($wf | str contains '${{ env.DENSE_OUTPUT }}/comparison.json')
    assert ($wf | str contains 'wide_dense:')
    assert ($wf | str contains "github.event_name == 'workflow_dispatch' && inputs.wide_dense")
    assert ($wf | str contains '"$EXPECTED_SHA" "$WIDE_OUTPUT" /opt/google/chrome/chrome /usr/bin/timeout --wide')
    assert ($wf | str contains 'name: chromium-dense-wide-${{ github.sha }}-${{ github.run_attempt }}')
    assert ($wf | str contains 'scripts/ci/chromium_grid.nu')
}
def main [] { run-tests }

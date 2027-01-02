#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../layout-browser/grid-intrinsic.nu [manifest validate-manifest generated capture grid-compare]
use ../layout-browser/grid-capture.nu [result-text both]
const ROOT = (path self | path dirname | path join '..' 'layout-browser')
const MANIFEST = ($ROOT | path join 'grid-intrinsic.json')
const OLD = ($ROOT | path join 'captures' 'chrome-154-provenance.json')

def synthetic [m: record] {
    {schema: 1, cases: ($m.cases | each {|c| {id: $c.id, rects: (if ('percent_height' in ($c | columns)) or ('second' in ($c | columns)) { [[0 0 200 100] [0 0 100 10] [0 0 60 10] [0 0 10 40]] } else { [[0 0 200 100] [0 0 100 10] [0 0 60 10]] })} })}
}
def 'test grid browser: cases are generated but not captured' [] {
    let m = (manifest $MANIFEST)
    let g = (generated $m)
    assert equal ($m.cases | length) 23
    assert ($g.tsv | str contains "partial_weighted\t20\t2\t1\t80\t0\t0\t0\t2\t0\t0\t0\t0\t0\t0\t0\t0\t-\n")
    assert ($g.tsv | str contains "full_auto_tail\t20\t1\t1\t90\t2\t0\t0\t3\t1\t0\t0\t0\t0\t0\t0\t0\t-\n")
    assert ($g.tsv | str contains "logical_asymmetric_ltr\t20\t2\t1\t70\t3\t2\t9\t3\t0\t1\t0\t0\t0\t0\t0\t0\t-\n")
    assert ($g.tsv | str contains "auto_row_percent_height\t100\t1\t1\t20\t0\t0\t0\t1\t1\t0\t50\t40\t0\t0\t0\t0\t-\n")
    assert ($g.tsv | str contains "span_across_auto_and_bounded\t0\t0\t0\t90\t0\t0\t0\t2\t0\t0\t0\t0\t10\t0\t0\t1\tauto|minmax:20:100|fill:1\n")
    assert ($g.tsv | str contains "spans_across_mixed_four_tracks\t0\t0\t0\t60\t0\t0\t0\t2\t0\t0\t0\t0\t40\t0\t0\t2\tauto|minmax:20:100|fill:1|fill:1\n")
    assert ($g.html | str contains 'height:`${c.percent_height}%`')
    assert ($g.html | str contains 'height:`${c.intrinsic_height}px`')
    assert ($g.html | str contains 'direction:ltr;writing-mode:horizontal-tb')
    assert ($g.html | str contains 'child.style.marginInlineStart=')
    assert ($g.html | str contains 'child.style.marginInlineEnd=')
    assert ($g.html | str contains 'minmax(0,')
    assert ($g.html | str contains "kind==='fill'")
    assert ($g.html | str contains "`minmax(${a}px, ${b}px)`")
    assert ($g.html | str contains 'c.tracks.map(track).join')
    assert ($g.tsv | str contains "offset_single_then_span\t20\t2\t1\t30\t2\t0\t0\t1\t0\t0\t0\t0\t90\t2\t1\t2\t-\n")
    assert ($g.html | str contains 'gridColumn:`span ${c.second.span}`')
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
    assert error {|| validate-manifest ($m | update cases.10.logical 2) }
    assert error {|| validate-manifest ($m | update cases.10.logical '1') }
    assert error {|| validate-manifest ($m | update cases.13.percent_height 0) }
    assert error {|| validate-manifest ($m | update cases.13.intrinsic_height 0) }
    assert error {|| validate-manifest ($m | update cases.13.span 2) }
    assert error {|| validate-manifest ($m | update cases.13.gap 1) }
    assert error {|| validate-manifest ($m | update cases.13 {|row| $row | reject intrinsic_height }) }
    assert error {|| validate-manifest ($m | update cases.14.second.span 0) }
    assert error {|| validate-manifest ($m | update cases.14.second.span 4) }
    assert error {|| validate-manifest ($m | update cases.14.second.child_width 256) }
    assert error {|| validate-manifest ($m | update cases.14.second {|row| $row | reject margin_left }) }
    assert error {|| validate-manifest ($m | upsert cases.13.second $m.cases.14.second) }
}
def 'test grid browser: named tracks are bounded and emitted' [] {
    let m = (manifest $MANIFEST)
    # Column 18 is the first named-track case: three columns, a span of two.
    assert equal ($m.cases.18.id) 'span_across_auto_and_bounded'
    assert error {|| validate-manifest ($m | update cases.18.tracks.0 'bogus:1') }
    assert error {|| validate-manifest ($m | update cases.18.tracks.0 'fill:0') }
    assert error {|| validate-manifest ($m | update cases.18.tracks.0 'fixed:300') }
    assert error {|| validate-manifest ($m | update cases.18.tracks.0 'minmax:100:20') }
    assert error {|| validate-manifest ($m | update cases.18.tracks.0 'minmax:20:200') }
    assert error {|| validate-manifest ($m | update cases.18.tracks.0 'minmax:20') }
    assert error {|| validate-manifest ($m | update cases.18.tracks.0 4) }
    assert error {|| validate-manifest ($m | update cases.18 {|row| $row | upsert tracks ['auto'] }) }
    assert error {|| validate-manifest ($m | update cases.18 {|row| $row | upsert tracks ['auto' 'minmax:20:100' 'fill:1' 'fill:1' 'fill:1'] }) }
    assert error {|| validate-manifest ($m | update cases.18 {|row| $row | upsert tracks 'auto|minmax:20:100' }) }
    assert error {|| validate-manifest ($m | update cases.18.span 4) }
    assert error {|| validate-manifest ($m | update cases.18.second.span 4) }
    # A named-track case takes neither the three-column spelling nor the percent-height mode.
    assert error {|| validate-manifest ($m | update cases.18 {|row| $row | upsert fixed 20 }) }
    assert error {|| validate-manifest ($m | update cases.18 {|row| $row | upsert last_auto 0 }) }
    assert error {|| validate-manifest ($m | update cases.18 {|row| $row | upsert percent_height 50 | upsert intrinsic_height 40 }) }
    # The legacy spelling still needs all of its own fields.
    assert error {|| validate-manifest ($m | update cases.0 {|row| $row | reject fr2 }) }
    assert error {|| validate-manifest ($m | update cases.0 {|row| $row | upsert tracks ['auto' 'auto'] }) }
    # Four columns are named one by one, and a span of four covers them all.
    assert equal ((validate-manifest ($m | update cases.21.span 4)).cases.21.span) 4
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
    let missing_leaf = ($b | update cases.13.rects ($b.cases.13.rects | drop))
    assert error {|| grid-compare $m $missing_leaf $walks 'box-model' $tsv }
    let missing_second = ($b | update cases.14.rects ($b.cases.14.rects | drop))
    assert error {|| grid-compare $m $missing_second $walks 'box-model' $tsv }
    let changed_second = ($walks | update toolkit.cases.14.rects.3.0 1)
    assert equal ((grid-compare $m $b $changed_second 'box-model' $tsv) | length) 1
    let changed_leaf = ($walks | update toolkit.cases.13.rects.3.3 41)
    assert equal ((grid-compare $m $b $changed_leaf 'box-model' $tsv) | length) 1
    let duplicate = ($b | update cases.0.id $b.cases.1.id)
    assert error {|| grid-compare $m $duplicate $walks 'box-model' $tsv }
}

def 'test grid capture: only complete unique result at requested DPR is accepted' [] {
    let good = '<pre id="result" data-state="done">{"schema":1,"user_agent":"Chrome/154","device_pixel_ratio":2,"cases":[]}</pre>'
    assert equal ((result-text $good 2.0 | from json).user_agent) 'Chrome/154'
    assert error {|| result-text ($good | str replace 'done' 'running') 2.0 }
    assert error {|| result-text $'($good)($good)' 2.0 }
    assert error {|| result-text $good 1.0 }
    assert error {|| result-text '<pre id="result" data-state="done">&quot;bad&quot;</pre>' 2.0 }
    assert error {|| result-text '<pre id="result" data-state="done">not json</pre>' 2.0 }
    assert error {|| result-text ($good | str replace 'Chrome/154' '') 2.0 }
}

def 'test grid capture: both independent modes must match browser and their two walks' [] {
    let m = (manifest $MANIFEST); let tsv = (generated $m).tsv; let b = (synthetic $m)
    let c = {manifest: $m, browser: $b, tsv: $tsv}
    let fixed = {feature_mode: 'box-model', cases_tsv: $tsv, toolkit: $b, tsubo: $b}
    let alloc = ($fixed | update feature_mode 'box-model,alloc')
    assert equal (both $c $fixed $alloc) {fixed: [], alloc: [], cross_mode: []}
    # Both modes can be within one browser pixel and agree within each walk,
    # yet differ from one another. That must still fail exact mode parity.
    let close = ($alloc | update toolkit.cases.0.rects.1.2 101 | update tsubo.cases.0.rects.1.2 101)
    let close_diff = (both $c $fixed $close)
    assert equal $close_diff.fixed []
    assert equal $close_diff.alloc []
    assert equal ($close_diff.cross_mode | length) 2
    assert error {|| both $c $fixed $fixed }
    assert error {|| both $c ($fixed | update cases_tsv 'wrong') $alloc }
    let changed = ($alloc | update tsubo.cases.0.rects.1.2 103)
    let diff = (both $c $fixed $changed)
    assert equal ($diff.fixed | length) 0
    assert (($diff.alloc | length) > 0)
    let browser_changed = ($c | update browser.cases.1.rects.1.0 4)
    let diff = (both $browser_changed $fixed $alloc)
    assert (($diff.fixed | length) > 0)
    assert (($diff.alloc | length) > 0)
}

def main [] { run-tests }

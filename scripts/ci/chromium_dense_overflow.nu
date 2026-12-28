#!/usr/bin/env nu
# Actual Chrome DOM against three independently run dense layout walks.
use chromium_grid.nu [guard require-one-test]
use ../layout-browser/grid-capture.nu [result-text]
use ../layout-browser/driver.nu [validate-records]
const ROOT = (path self | path dirname | path join '..' '..' | path expand --strict)
const TEMPLATE = ($ROOT | path join crates fusuma-platform-web tests host-browser dense-overflow-template.html)

def fail [s: string] { error make {msg: $'UNVERIFIED: ($s)'} }
export def validate [m: record] {
    if (($m | columns | sort) != [cases description schema]) or $m.schema != 1 or ($m.cases | is-empty) { fail 'manifest shape' }
    mut ids = []
    for c in $m.cases {
        if (($c | columns | sort) != [cols gap height id spans width]) { fail 'unsupported case fields' }
        if (($c.id | describe) != 'string') or ($c.id !~ '^[a-z][a-z0-9_]*$') or ($c.id in $ids) { fail 'bad or duplicate id' }
        $ids = ($ids | append $c.id)
        for bound in [{key: cols, lo: 2, hi: 16} {key: width, lo: 1, hi: 200} {key: height, lo: 1, hi: 50} {key: gap, lo: 0, hi: 10}] {
            let x = ($c | get $bound.key)
            if (($x | describe) != 'int') or $x < $bound.lo or $x > $bound.hi { fail $'unsupported ($bound.key)' }
        }
        if (($c.spans | describe) !~ '^list') or ($c.spans | length) < 2 or ($c.spans | length) > 16 { fail 'unsupported children' }
        for span in $c.spans { if (($span | describe) != 'int') or $span < 1 or $span > $c.cols { fail 'unsupported span' } }
    }
    $m
}
export def validate-wide [m: record] {
    let m = (validate $m)
    for c in $m.cases {
        if $c.cols < 9 or ($c.spans | any {|span| $span > 15}) { fail 'unsupported wide toolkit span or column count' }
        let gaps = (($c.cols - 1) * $c.gap)
        if $c.width < $gaps or (($c.width - $gaps) mod $c.cols) != 0 { fail 'wide pilot requires nonnegative divisible equal tracks' }
    }
    $m
}
export def generated [m: record] {
    let tsv = (($m.cases | each {|c| [$c.id $c.cols $c.width $c.height $c.gap ($c.spans | each { into string } | str join ',')] | each { into string } | str join "\t" } | str join "\n") + "\n")
    let html = (open --raw $TEMPLATE | str replace '__CASES__' ($m.cases | to json -r | str replace -a '<' '\u003c'))
    {tsv: $tsv, html: $html}
}
export def differences [m: record, browser: record, walks: record] {
    if $walks.schema != 1 { fail 'walk schema' }
    let shape = {cases: ($m.cases | each {|c| {id: $c.id, children: ([null] | append ($c.spans | each --keep-empty { null }))} })}
    validate-records $shape $browser 'browser'
    for walk in [toolkit tsubo unindexed] { validate-records $shape ($walks | get $walk) $walk }
    mut differences = []
    for c in $m.cases {
        let b = ($browser.cases | where id == $c.id | get 0.rects)
        let t = ($walks.tsubo.cases | where id == $c.id | get 0.rects)
        for walk in [toolkit tsubo unindexed] {
            let w = ($walks | get $walk | get cases | where id == $c.id | get 0.rects)
            for i in 0..(($b | length) - 1) {
                for axis in 0..3 {
                    let actual = ($w | get $i | get $axis); let expected = ($b | get $i | get $axis); let generic = ($t | get $i | get $axis)
                    if (($actual - $expected) | math abs) > 1 { $differences = ($differences | append {case: $c.id, walk: $walk, node: $i, axis: $axis, browser: $expected, actual: $actual}) }
                    if $actual != $generic { $differences = ($differences | append {case: $c.id, walk: $walk, node: $i, axis: $axis, tsubo: $generic, actual: $actual}) }
                }
            }
        }
    }
    $differences
}
def main [expected: string, output: path, browser: path, timer: path, --wide] {
    let head = (^git -C $ROOT rev-parse HEAD | str trim)
    guard $expected $head (^git -C $ROOT status --porcelain --untracked-files=no)
    let out = ($output | path expand)
    if $out !~ '^/[A-Za-z0-9_./-]+$' or ($out | path exists) or $out == $ROOT or ($out | str starts-with $'($ROOT)/') { fail 'new simple absolute output outside source required' }
    if not ($browser | path exists) or not ($timer | path exists) { fail 'Chrome or timeout unavailable' }
    let manifest = ($ROOT | path join scripts layout-browser (if $wide { 'dense-wide.json' } else { 'dense-overflow.json' }))
    let m = (if $wide { validate-wide (open $manifest) } else { validate (open $manifest) }); let g = (generated $m)
    let executable = ($browser | path expand --strict); let timeout = ($timer | path expand --strict)
    let bin_hash = (open --raw $executable | hash sha256)
    let version = (do { ^$timeout 10s $executable --version } | complete)
    if $version.exit_code != 0 or ($version.stdout | str trim) !~ '(Chromium|Chrome)' { fail 'browser version check' }
    mkdir $out
    $g.html | save --raw ($out | path join index.html)
    $g.tsv | save --raw ($out | path join cases.tsv)
    let cmd = (do { ^$timeout 90s $executable --headless --disable-background-networking --disable-extensions --no-first-run --no-default-browser-check --force-device-scale-factor=2 --window-size=1280,720 $'--user-data-dir=($out)/profile' --dump-dom $'file://($out)/index.html' } | complete)
    $cmd.stdout | save --raw ($out | path join dom.html); $cmd.stderr | save --raw ($out | path join browser.stderr)
    if $cmd.exit_code != 0 or (open --raw $executable | hash sha256) != $bin_hash { fail 'browser execution or hash' }
    let text = (result-text $cmd.stdout 2.0); let observed = ($text | from json)
    $text | save --raw ($out | path join browser.json)
    {schema: 1, source_commit: $head, manifest_sha256: (open --raw $manifest | hash sha256), html_sha256: ($g.html | hash sha256), tsv_sha256: ($g.tsv | hash sha256), browser_sha256: ($text | hash sha256), browser_executable_sha256: $bin_hash, browser_version: ($version.stdout | str trim), user_agent: $observed.user_agent, device_pixel_ratio: $observed.device_pixel_ratio, scope: 'hosted Chrome observation and alloc dense walks; no physical presentation'} | to json --indent 2 | save ($out | path join provenance.json)
    cd $ROOT
    $env.DENSE_CASES = ($out | path join cases.tsv); $env.DENSE_WALKS = ($out | path join walks.json)
    let run = (do { ^cargo test --locked --offline --release -p fusuma-ui --no-default-features --features box-model,alloc --test walks_agree browser_dense_overflow_walks -- --ignored --exact --nocapture } | complete)
    {exit_code: $run.exit_code, stdout: ($run.stdout | ansi strip), stderr: ($run.stderr | ansi strip)} | to json --indent 2 | save ($out | path join replay.json)
    require-one-test $run 'dense overflow replay'
    if not ($env.DENSE_WALKS | path exists) { fail 'walk output missing' }
    let diff = (differences $m $observed (open $env.DENSE_WALKS))
    {schema: 1, tolerance_px: 1, differences: $diff} | to json --indent 2 | save ($out | path join comparison.json)
    if not ($diff | is-empty) { fail $'($diff | length) differences; inspect comparison' }
    print 'PASS: Chrome vs toolkit, indexed and unindexed Tsubo; alloc only'
}

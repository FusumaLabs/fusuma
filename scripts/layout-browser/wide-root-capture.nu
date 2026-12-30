#!/usr/bin/env nu
# Standalone Tsubo unit fixture and isolated Chromium reference, exact checkout.
const ROOT = (path self | path dirname | path join '..' '..' | path expand --strict)
const TEST = 'tree::extended_tree_tests::regression_wide_row_span_needs_state_in_every_walk'
def fail [s: string] { error make {msg: $'UNVERIFIED: ($s)'} }

export def verify [dom: string] {
    let matches = ($dom | parse -r '(?s)<pre id="result" data-state="done">(?P<value>.*?)</pre>')
    if ($matches | length) != 1 { fail 'missing, duplicate or incomplete result' }
    let raw = $matches.0.value
    if ($raw | str contains '&') or ($raw | str contains '<') { fail 'escaped result' }
    let d = (try { $raw | from json } catch { fail 'invalid result JSON' })
    if (($d | columns | sort) != [child_count dpr steps ua]) or $d.child_count != 37 or $d.dpr != 1 or (($d.ua | describe) != 'string') or ($d.ua !~ 'HeadlessChrome/') { fail 'browser identity or fixture shape' }
    let expected = [
        {row_span: 2 root: [0 0 200 30] crossing: [150 0 20 20] follower: [170 10 10 10]}
        {row_span: 1 root: [0 0 200 30] crossing: [150 0 20 10] follower: [150 10 10 10]}
        {row_span: 2 root: [0 0 200 30] crossing: [150 0 20 20] follower: [170 10 10 10]}
    ]
    if $d.steps != $expected { fail 'wide-root geometry mismatch; exact CSS pixels required' }
    $d
}

export def require-test [r: record] {
    if $r.exit_code != 0 or not ($r.stdout | str contains $'test ($TEST) ... ok') or not ($r.stdout | str contains 'test result: ok. 1 passed; 0 failed;') { fail 'standalone exact test missing or failed' }
}

def main [expected: string, output: path, browser: path, timer: path] {
    if $expected !~ '^[a-f0-9]{40}$' or (^git -C $ROOT rev-parse HEAD | str trim) != $expected or not (^git -C $ROOT status --porcelain | str trim | is-empty) { fail 'exact clean checkout required' }
    let out = ($output | path expand)
    if $out !~ '^/[A-Za-z0-9_./-]+$' or ($out | path exists) or $out == $ROOT or ($out | str starts-with $'($ROOT)/') { fail 'new simple absolute output outside checkout required' }
    let exe = ($browser | path expand --strict); let timeout = ($timer | path expand --strict)
    let html = ($ROOT | path join crates fusuma-platform-web tests host-browser wide-root-span.html)
    let js = ($ROOT | path join crates fusuma-platform-web tests host-browser wide-root-span.js)
    let exe_hash = (open --raw $exe | hash sha256)
    let version = (do { ^$timeout 10s $exe --version } | complete)
    if $version.exit_code != 0 or $version.stdout !~ '(Chromium|Chrome|Microsoft Edge)' { fail 'browser version' }
    let rustc = (do { ^rustc -Vv } | complete)
    if $rustc.exit_code != 0 { fail 'rustc unavailable' }
    mkdir $out
    let bin = ($out | path join tsubo-test)
    let build = (do { ^rustc --edition 2024 --test -D warnings --crate-name tsubo ($ROOT | path join crates tsubo src lib.rs) -o $bin } | complete)
    {exit_code: $build.exit_code stdout: $build.stdout stderr: $build.stderr} | to json --indent 2 | save ($out | path join build.json)
    if $build.exit_code != 0 { fail 'standalone compilation' }
    let run = (do { ^$bin $TEST --exact --nocapture } | complete)
    {exit_code: $run.exit_code stdout: $run.stdout stderr: $run.stderr} | to json --indent 2 | save ($out | path join tsubo.json)
    require-test $run
    let cmd = (do { ^$timeout 90s $exe --headless --disable-background-networking --disable-extensions --no-first-run --no-default-browser-check --force-device-scale-factor=1 --window-size=1280,720 $'--user-data-dir=($out)/profile' --dump-dom $'file://($html)' } | complete)
    $cmd.stdout | save --raw ($out | path join dom.html); $cmd.stderr | save --raw ($out | path join browser.stderr)
    if $cmd.exit_code != 0 or (open --raw $exe | hash sha256) != $exe_hash { fail 'browser exit or changed binary' }
    let observed = (verify $cmd.stdout)
    $observed | to json --indent 2 | save ($out | path join browser.json)
    if (^git -C $ROOT rev-parse HEAD | str trim) != $expected or not (^git -C $ROOT status --porcelain | str trim | is-empty) { fail 'source changed during run' }
    {source_commit: $expected, tsubo_test: $TEST, tsubo_binary_sha256: (open --raw $bin | hash sha256), rustc: $rustc.stdout, html_sha256: (open --raw $html | hash sha256), js_sha256: (open --raw $js | hash sha256), browser_sha256: $exe_hash, browser_version: ($version.stdout | str trim), scope: 'root and two selected children, exact integer CSS pixels; not nested or toolkit parity'} | to json --indent 2 | save ($out | path join provenance.json)
    print 'PASS: standalone wide-root regression and isolated Chromium match three selected boxes through span reuse'
}

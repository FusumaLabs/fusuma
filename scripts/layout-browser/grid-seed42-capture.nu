#!/usr/bin/env nu
# Exact-checkout Chromium check for seed 42, case 17849.
const ROOT = (path self | path dirname | path join '..' '..' | path expand --strict)

export def verify [dom: string] {
    let matches = ($dom | parse -r '(?s)<pre id="result" data-state="done">(?P<value>.*?)</pre>')
    if ($matches | length) != 1 { error make {msg: 'UNVERIFIED: result missing, duplicated, or incomplete'} }
    let value = $matches.0.value
    if ($value | str contains '&') or ($value | str contains '<') { error make {msg: 'UNVERIFIED: escaped output'} }
    let data = ($value | from json)
    if ($data | get -o devicePixelRatio) != 1 or (($data | get -o ua | default '') !~ 'HeadlessChrome/') {
        error make {msg: 'UNVERIFIED: browser identity or scale'}
    }
    let expected = [[0 8 26 49] [325 4 168 57] [501 4 116 59] [0 65 188 63] [198 78 41 38]]
    if (($data | get -o rects | default [] | length) != 5) { error make {msg: 'UNVERIFIED: rectangle count'} }
    for i in 0..4 {
        let actual = ($data.rects | get $i)
        for axis in 0..3 {
            let key = ([x y width height] | get $axis)
            let observed = ($actual | get $key)
            if (($observed | describe) not-in [int float]) or (($observed - ($expected | get $i | get $axis) | math abs) > 1) {
                error make {msg: $'UNVERIFIED: case 17849 child ($i) ($key) exceeds 1px: ($observed)'}
            }
        }
    }
    $data
}

def main [expected: string, output: path, browser: path, timer: path] {
    if $expected !~ '^[a-f0-9]{40}$' or (^git -C $ROOT rev-parse HEAD | str trim) != $expected or not (^git -C $ROOT status --porcelain --untracked-files=no | str trim | is-empty) {
        error make {msg: 'INPUT ERROR: exact clean tracked revision required'}
    }
    let exe = ($browser | path expand --strict)
    let timeout = ($timer | path expand --strict)
    let target = ($output | path expand)
    if $target !~ '^/[A-Za-z0-9_./-]+$' or ($target | path exists) or $target == $ROOT or ($target | str starts-with $'($ROOT)/') {
        error make {msg: 'INPUT ERROR: new output outside checkout required'}
    }
    let html = ($ROOT | path join 'crates/fusuma-platform-web/tests/host-browser/grid-seed42-17849.html')
    let js = ($ROOT | path join 'crates/fusuma-platform-web/tests/host-browser/grid-seed42-17849.js')
    let hash = (open --raw $exe | hash sha256)
    let version = (do { ^$timeout '10s' $exe --version } | complete)
    if $version.exit_code != 0 or ($version.stdout !~ '(Chromium|Chrome)') { error make {msg: 'UNVERIFIED: browser version'} }
    mkdir $target
    let r = (do { ^$timeout '90s' $exe --headless --disable-background-networking --disable-extensions --no-first-run --no-default-browser-check --force-device-scale-factor=1 --window-size=1280,720 $'--user-data-dir=($target)/profile' --dump-dom $'file://($html)' } | complete)
    $r.stdout | save --raw ($target | path join 'dom.html')
    $r.stderr | save --raw ($target | path join 'browser.stderr')
    if $r.exit_code != 0 { error make {msg: $'UNVERIFIED: browser exit ($r.exit_code)'} }
    if (open --raw $exe | hash sha256) != $hash { error make {msg: 'UNVERIFIED: browser executable changed'} }
    let data = (verify $r.stdout)
    $data | to json --indent 2 | save ($target | path join 'browser.json')
    {source_commit: $expected, html_sha256: (open --raw $html | hash sha256), js_sha256: (open --raw $js | hash sha256), browser_sha256: $hash, browser_version: ($version.stdout | str trim), browser_exit_code: $r.exit_code, scope: 'one Chromium layout fixture; not display or broad CSS conformity'} | to json --indent 2 | save ($target | path join 'provenance.json')
    print 'PASS: seed-42 case 17849 matches candidate rectangles within one CSS pixel'
}

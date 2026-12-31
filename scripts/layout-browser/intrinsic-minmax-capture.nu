#!/usr/bin/env nu
# Exact-checkout max-content minmax/fill comparison. Importing does not run Chromium.
const ROOT = (path self | path dirname | path join '..' '..' | path expand --strict)

export def verify [dom: string, tsubo: record] {
    let matches = ($dom | parse -r '(?s)<pre id="result" data-state="done">(?P<value>.*?)</pre>')
    if ($matches | length) != 1 { error make {msg: 'UNVERIFIED: missing, duplicate or incomplete browser result'} }
    let value = $matches.0.value
    if ($value | str contains '&') or ($value | str contains '<') { error make {msg: 'UNVERIFIED: escaped output'} }
    let data = ($value | from json)
    if ($data | get -o devicePixelRatio) != 1 or (($data | get -o ua | default '') !~ 'HeadlessChrome/') {
        error make {msg: 'UNVERIFIED: browser identity or scale'}
    }
    if (($data | get -o cases | default [] | describe) !~ '^(list|table)') or (($data.cases | length) != 6) {
        error make {msg: 'UNVERIFIED: case count'}
    }
    let expected = [{id: separate, tracks: [100 10], children: [80 10]} {id: spanning, tracks: [100 50], children: [150]} {id: auto-separate, tracks: [80 100 10], children: [80 0 10]} {id: auto-multi, tracks: [80 100 15 30], children: [80 0 10 30]} {id: auto-flex-span, tracks: [80 100 30 60], children: [80 0 90]} {id: auto-nonflex-span, tracks: [130 100 15 30], children: [80 0 10 30 150]}]
    for i in 0..5 {
        let want = ($expected | get $i)
        let actual = ($data.cases | get $i)
        if ($actual | get -o id) != $want.id { error make {msg: 'UNVERIFIED: case identity/order'} }
        if ($tsubo | get -o $want.id) != $want.tracks { error make {msg: $'UNVERIFIED: Tsubo tracks for ($want.id)'} }
        let parts = (($actual | get -o tracks | default '') | split row ' ')
        if ($parts | length) != ($want.tracks | length) { error make {msg: 'UNVERIFIED: computed track count'} }
        let tracks = ($parts | each {|part|
            let parsed = ($part | parse -r '^(?P<value>[0-9]+(?:\.[0-9]+)?)px$')
            if ($parsed | length) != 1 { error make {msg: 'UNVERIFIED: computed track format'} }
            $parsed.0.value | into float
        })
        if $tracks != $want.tracks { error make {msg: $'UNVERIFIED: browser tracks for ($want.id): ($tracks)'} }
        if ($actual | get -o width) != ($want.tracks | math sum) { error make {msg: $'UNVERIFIED: browser width for ($want.id)'} }
        if ($actual | get -o children) != $want.children { error make {msg: $'UNVERIFIED: child widths for ($want.id)'} }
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
    let html = ($ROOT | path join 'crates/fusuma-platform-web/tests/host-browser/intrinsic-minmax-fill.html')
    let js = ($ROOT | path join 'crates/fusuma-platform-web/tests/host-browser/intrinsic-minmax-fill.js')
    let helper = ($ROOT | path join 'scripts/layout-browser/intrinsic-minmax-tsubo.rs')
    let lib = ($ROOT | path join 'crates/tsubo/src/lib.rs')
    let browser_hash = (open --raw $exe | hash sha256)
    let version = (do { ^$timeout '10s' $exe --version } | complete)
    if $version.exit_code != 0 or ($version.stdout !~ '(Chromium|Chrome)') { error make {msg: 'UNVERIFIED: browser version'} }
    mkdir $target
    let r = (do { ^$timeout '90s' $exe --headless --disable-background-networking --disable-extensions --no-first-run --no-default-browser-check --force-device-scale-factor=1 --window-size=1280,720 $'--user-data-dir=($target)/profile' --dump-dom $'file://($html)' } | complete)
    $r.stdout | save --raw ($target | path join 'dom.html')
    $r.stderr | save --raw ($target | path join 'browser.stderr')
    if $r.exit_code != 0 or (open --raw $exe | hash sha256) != $browser_hash { error make {msg: 'UNVERIFIED: browser process or executable'} }
    let rlib = ($target | path join 'libtsubo.rlib')
    let binary = ($target | path join 'tsubo-capture')
    let build = (do { ^rustc --edition 2024 --crate-name tsubo --crate-type rlib -D warnings $lib -o $rlib } | complete)
    if $build.exit_code != 0 { error make {msg: $'UNVERIFIED: Tsubo library compilation: ($build.stderr)'} }
    let build_helper = (do { ^rustc --edition 2024 -D warnings $helper --extern $'tsubo=($rlib)' -o $binary } | complete)
    if $build_helper.exit_code != 0 { error make {msg: $'UNVERIFIED: Tsubo capture compilation: ($build_helper.stderr)'} }
    let run = (do { ^$timeout '10s' $binary } | complete)
    if $run.exit_code != 0 { error make {msg: 'UNVERIFIED: Tsubo capture execution'} }
    $run.stdout | save --raw ($target | path join 'tsubo.json')
    let measured = ($run.stdout | from json)
    let data = (verify $r.stdout $measured)
    $data | to json --indent 2 | save ($target | path join 'browser.json')
    if (^git -C $ROOT rev-parse HEAD | str trim) != $expected or not (^git -C $ROOT status --porcelain --untracked-files=no | str trim | is-empty) { error make {msg: 'UNVERIFIED: checkout changed during capture'} }
    {source_commit: $expected, html_sha256: (open --raw $html | hash sha256), js_sha256: (open --raw $js | hash sha256), helper_sha256: (open --raw $helper | hash sha256), tsubo_binary_sha256: (open --raw $binary | hash sha256), rustc: (^rustc -Vv), browser_sha256: $browser_hash, browser_version: ($version.stdout | str trim), scope: 'six max-content compact track fixtures; not whole-tree, toolkit, display or broad CSS conformity'} | to json --indent 2 | save ($target | path join 'provenance.json')
    print 'PASS: Chromium tracks, grid and child widths agree with actual Tsubo tracks'
}

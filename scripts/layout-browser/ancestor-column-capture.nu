#!/usr/bin/env nu
# Observation only: this does not compare the browser with either Fusuma walk.
use grid-capture.nu result-text
use ../ci/chromium_grid.nu guard
const ROOT = (path self | path dirname | path join '..' '..' | path expand --strict)
const FIXTURE = ($ROOT | path join 'crates' 'fusuma-platform-web' 'tests' 'host-browser' 'ancestor-column.html')

def fail [s: string] { error make {msg: $'UNVERIFIED: ($s)'} }

# Validate framing and completeness, not expected layout values. Output is an
# observation, including the zero-height indefinite case if Chrome gives one.
export def observation [dom: string, dpr: float] {
    let raw = (result-text $dom $dpr)
    let b = ($raw | from json)
    if (($b | get -o cases | describe) !~ '^(list|table)') or (($b.cases | length) != 4) { fail 'expected exactly four cases' }
    if (($b.cases | get id | sort) != [fixed intrinsic max_only percent]) { fail 'missing or duplicated case id' }
    for c in $b.cases {
        if (($c | get -o parent | describe) !~ '^list') or (($c.parent | length) != 2) or (($c | get -o children | describe) !~ '^list') or (($c.children | length) != 2) { fail 'parent and two child rectangles required' }
        for rect in [$c.parent ...$c.children] {
            if (($rect | describe) !~ '^list') or (($rect | length) not-in [2 4]) { fail 'invalid rectangle' }
            for v in $rect {
                if (($v | describe) not-in [int float]) or ($v < -1000000) or ($v > 1000000) { fail 'invalid coordinate' }
            }
        }
        for rect in $c.children { if ($rect | length) != 4 { fail 'child rectangle needs x y width height' } }
    }
    $raw
}

def main [expected: string, output: path, browser: path, timer: path] {
    let head = (^git -C $ROOT rev-parse HEAD | str trim)
    guard $expected $head (^git -C $ROOT status --porcelain --untracked-files=no)
    let out = ($output | path expand)
    if $out !~ '^/[A-Za-z0-9_./-]+$' or ($out | path exists) or $out == $ROOT or ($out | str starts-with $'($ROOT)/') { fail 'output must be a new simple absolute path outside source tree' }
    let exe = ($browser | path expand --strict)
    let timeout_bin = ($timer | path expand --strict)
    let exe_hash = (open --raw $exe | hash sha256)
    let version = (do { ^$timeout_bin '10s' $exe --version } | complete)
    if $version.exit_code != 0 or ($version.stdout | str trim) !~ '(Chromium|Chrome)' { fail 'browser version check failed' }
    let html = (open --raw $FIXTURE)
    mkdir $out
    $html | save --raw ($out | path join 'index.html')
    let result = (do { ^$timeout_bin '90s' $exe --headless --disable-background-networking --disable-extensions --no-first-run --no-default-browser-check '--force-device-scale-factor=2' --window-size=1280,720 $'--user-data-dir=($out)/profile' --dump-dom $'file://($out)/index.html' } | complete)
    $result.stdout | save --raw ($out | path join 'dom.html')
    $result.stderr | save --raw ($out | path join 'browser.stderr')
    if $result.exit_code != 0 { fail $'browser failed or timed out: ($result.exit_code)' }
    if (open --raw $exe | hash sha256) != $exe_hash { fail 'browser executable changed during capture' }
    let raw = (observation $result.stdout 2.0)
    $raw | save --raw ($out | path join 'browser.json')
    let b = ($raw | from json)
    {schema: 1, kind: 'wrapped_column_ancestor_definiteness_observation', source_commit: $head, fixture_sha256: ($html | hash sha256), browser_sha256: ($raw | hash sha256), browser_executable_sha256: $exe_hash, browser_version: ($version.stdout | str trim), browser_user_agent: $b.user_agent, device_pixel_ratio: $b.device_pixel_ratio, runner_os: ($env.RUNNER_OS? | default 'unknown'), image_version: ($env.ImageVersion? | default 'unknown'), captured_at: (date now | date to-timezone UTC | format date '%Y-%m-%dT%H:%M:%SZ'), method: 'Chromium --headless --dump-dom local file, isolated profile', status: 'observation only; not a Fusuma parity result'} | to json --indent 2 | save ($out | path join 'provenance.json')
    print 'CAPTURE ONLY: wrapped column ancestor browser rectangles saved; no layout parity asserted'
}

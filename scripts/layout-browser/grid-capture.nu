#!/usr/bin/env nu
# Operator-triggered capture. No browser is started by importing this module.
use grid-intrinsic.nu [manifest generated capture]
const ROOT = (path self | path dirname | path join '..' '..' | path expand --strict)

def fail [s: string] { error make {msg: $'UNVERIFIED: ($s)'} }

# Extract the exact browser text node from Chromium's serialized DOM. Refuse an
# unfinished page, duplicates, markup/entities, malformed JSON, and wrong DPR.
export def result-text [dom: string, dpr: float] {
    let matches = ($dom | parse -r '(?s)<pre id="result" data-state="done">(?P<value>.*?)</pre>')
    if ($matches | length) != 1 { fail 'result missing, incomplete, or duplicated' }
    let value = $matches.0.value
    if ($value | str contains '&') or ($value | str contains '<') { fail 'serialized result contains markup or escaped entities' }
    let b = ($value | from json)
    if ($b | get -o schema) != 1 or ($b | get -o device_pixel_ratio) != $dpr or (($b | get -o user_agent | describe) != 'string') or (($b | get user_agent | str trim | is-empty)) { fail 'invalid browser result, UA, or DPR' }
    $value
}

# Compare both modes against the same capture. Neither missing nor aliased walk
# file is accepted. The JSON is still self-reported, not a signed build receipt.
export def both [c: record, fixed: record, alloc: record] {
    use grid-intrinsic.nu grid-compare
    let a = (grid-compare $c.manifest $c.browser $fixed 'box-model' $c.tsv)
    let b = (grid-compare $c.manifest $c.browser $alloc 'box-model,alloc' $c.tsv)
    mut cross_mode = []
    for case in $c.manifest.cases {
        for walk in [toolkit tsubo] {
            let x = ($fixed | get $walk | get cases | where id == $case.id | get 0.rects)
            let y = ($alloc | get $walk | get cases | where id == $case.id | get 0.rects)
            for i in 0..(($x | length) - 1) {
                for axis in 0..3 {
                    let left = ($x | get $i | get $axis)
                    let right = ($y | get $i | get $axis)
                    if $left != $right { $cross_mode = ($cross_mode | append {walk: $walk, case: $case.id, node: $i, axis: ([x y width height] | get $axis), left: $left, right: $right, comparison: fixed_vs_alloc}) }
                }
            }
        }
    }
    {fixed: $a, alloc: $b, cross_mode: $cross_mode}
}

def main [] { print 'Operator-only Chromium capture and fixed+alloc comparison; see --help.' }

# Capture from the generated local file with an isolated new browser profile.
# timeout-bin must be a GNU-compatible timeout; browser and timeout are explicit.
def 'main capture' [manifest_path: path, out: path, browser: path, timeout_bin: path, dpr: float, host: string, commit: string] {
    if not ($dpr > 0 and $dpr <= 4) or ($host | str trim | is-empty) or ($commit !~ '^[a-f0-9]{40}$') { fail 'invalid requested DPR, host, or revision' }
    let root = $ROOT
    let head = (^git -C $root rev-parse HEAD | str trim)
    if $head != $commit { fail 'source revision mismatch' }
    if not ((^git -C $root status --porcelain --untracked-files=no | str trim | is-empty)) { fail 'source tree contains tracked edits' }
    let exe = ($browser | path expand --strict)
    let timer = ($timeout_bin | path expand --strict)
    let target = ($out | path expand)
    # Use a simple absolute path so that the file URL is unambiguous. No
    # overwrite, existing profile, shell evaluation, or --no-sandbox flag.
    if $target !~ '^/[A-Za-z0-9_./-]+$' or ($target | path exists) or $target == $root or ($target | str starts-with $'($root)/') { fail 'output must be a new simple absolute path outside the source tree' }
    let m = (manifest $manifest_path)
    let g = (generated $m)
    let binary_hash = (open --raw $exe | hash sha256)
    let version = (do { ^$timer '10s' $exe --version } | complete)
    if $version.exit_code != 0 or ($version.stdout | str trim) !~ '(Chromium|Chrome)' { fail 'browser version check failed' }
    mkdir $target
    $g.html | save --raw ($target | path join 'index.html')
    $g.tsv | save --raw ($target | path join 'cases.tsv')
    let url = $'file://($target)/index.html'
    let result = (do { ^$timer '90s' $exe --headless --disable-background-networking --disable-extensions --no-first-run --no-default-browser-check $'--force-device-scale-factor=($dpr)' --window-size=1280,720 $'--user-data-dir=($target)/profile' --dump-dom $url } | complete)
    $result.stdout | save --raw ($target | path join 'dom.html')
    $result.stderr | save --raw ($target | path join 'browser.stderr')
    if $result.exit_code != 0 { fail $'Chromium failed or timed out: ($result.exit_code)' }
    if (open --raw $exe | hash sha256) != $binary_hash { fail 'browser executable changed during capture' }
    let value = (result-text $result.stdout $dpr)
    $value | save --raw ($target | path join 'browser.json')
    let b = ($value | from json)
    let p = {schema: 1, kind: 'local_chromium_capture', source_commit: $commit, manifest_sha256: (open --raw $manifest_path | hash sha256), generated_html_sha256: ($g.html | hash sha256), generated_tsv_sha256: ($g.tsv | hash sha256), browser_file: 'browser.json', browser_sha256: ($value | hash sha256), browser_user_agent: $b.user_agent, device_pixel_ratio: $b.device_pixel_ratio, browser_version: ($version.stdout | str trim), browser_executable: $exe, browser_executable_sha256: $binary_hash, host: $host, captured_at: (date now | date to-timezone UTC | format date '%Y-%m-%dT%H:%M:%SZ'), method: 'Chromium --headless --dump-dom local file, isolated profile', status: 'capture only; walk replay and comparison not yet verified'}
    $p | to json --indent 2 | save ($target | path join 'provenance.json')
    capture $manifest_path ($target | path join 'provenance.json') | ignore
    print 'CAPTURE ONLY: browser and self-reported provenance saved; both replay modes remain unverified'
}

# Single fail-closed acceptance for both separately produced feature modes.
def 'main compare-both' [manifest_path: path, provenance: path, fixed_path: path, alloc_path: path, out: path] {
    let fixed_file = ($fixed_path | path expand --strict)
    let alloc_file = ($alloc_path | path expand --strict)
    if $fixed_file == $alloc_file or ($out | path exists) { fail 'distinct walk files and a new report are required' }
    let c = (capture $manifest_path $provenance)
    let fixed = (open $fixed_file); let alloc = (open $alloc_file)
    let differences = (both $c $fixed $alloc)
    {schema: 1, kind: 'grid_both_modes_comparison', capture_sha256: (open --raw $provenance | hash sha256), fixed_sha256: (open --raw $fixed_file | hash sha256), alloc_sha256: (open --raw $alloc_file | hash sha256), tolerance_px: 1, differences: $differences} | to json --indent 2 | save $out
    if not (($differences.fixed | is-empty) and ($differences.alloc | is-empty) and ($differences.cross_mode | is-empty)) { fail 'at least one mode or cross-mode comparison differs; inspect report' }
    print 'PASS: both mode records matched browser within 1px, their walks exactly, and fixed vs alloc exactly; capture/build provenance is self-reported'
}

#!/usr/bin/env nu
use std/assert
use ../bench/shader_eng04.nu [parse summarize]

def rejects [f: closure] { assert (try { do $f; false } catch { true }) }
def output [mode: string, elapsed: int = 100] {
    let n = 48 # 4 warm + 20 samples, batch 2
    let parses = (if $mode in [parse parse-draw] { $n } else { 0 })
    let draws = (if $mode in [reuse parse-draw] { $n } else { 0 })
    let samples = (0..<20 | each {|i| $"SHADER_SAMPLE sample=($i) elapsed_ns=($elapsed)" } | str join "\n")
    $"test shader_parse_execution ... ($samples)\nSHADER_META mode=($mode) warm=4 batch=2 samples=20 parses=($parses) draws=($draws) checksum=0123456789abcdef\ntest result: ok. 1 passed;"
}

def main [] {
    let reuse = (parse (output reuse) reuse 2 20)
    let both = (parse (output parse-draw 120) parse-draw 2 20)
    let parsed = (parse (output parse 40) parse 2 20)
    assert equal ($reuse.ns_per_operation | length) 20
    assert equal ($reuse.ns_per_operation | first) 50
    rejects { parse ((output reuse) | str replace 'sample=9 ' 'sample=8 ') reuse 2 20 | ignore }
    rejects { parse ((output reuse) | str replace 'draws=48' 'draws=0') reuse 2 20 | ignore }
    rejects { parse ((output parse) | str replace 'parses=48' 'parses=0') parse 2 20 | ignore }
    rejects { parse ((output parse-draw) | str replace 'checksum=0123456789abcdef' 'checksum=wrong') parse-draw 2 20 | ignore }
    rejects { parse ((output reuse) | str replace 'elapsed_ns=100' 'elapsed_ns=0') reuse 2 20 | ignore }
    let rows = [
        {mode: reuse pair: 0 result: $reuse}
        {mode: parse pair: 0 result: $parsed}
        {mode: parse-draw pair: 0 result: $both}
        {mode: parse-draw pair: 1 result: $both}
        {mode: parse pair: 1 result: $parsed}
        {mode: reuse pair: 1 result: $reuse}
    ]
    let summary = (summarize $rows)
    assert equal $summary.reuse.median_of_medians_ns 50
    assert equal $summary.parse.median_of_p95_ns 20
    assert equal $summary.paired_parse_draw_over_reuse_median 1.2
    rejects { summarize ($rows | skip 1) | ignore }

    # End-to-end driver exercise with synthetic commands only; no renderer or timings.
    let scratch = (($env.TMPDIR? | default '/tmp') | path join $"eng04-synthetic-(random uuid)")
    mkdir $scratch
    # The runner intentionally rejects outputs under its source root. Keep the
    # synthetic source and its receipts as siblings, just like a real run.
    let source_dir = ($scratch | path join source)
    mkdir $source_dir
    let source = ($source_dir | path expand)
    let git = ($scratch | path join git)
    '#!/bin/sh
case "$3" in
  status) exit 0;;
  rev-parse) if [ "$4" = --show-toplevel ]; then echo "$2"; else echo 1111111111111111111111111111111111111111; fi;;
esac
' | save $git
    let timeout = ($scratch | path join timeout)
    '#!/bin/sh
if [ "$1" = --version ]; then echo "timeout (GNU coreutils) synthetic"; exit 0; fi
shift 3
exec "$@"
' | save $timeout
    let binary = ($scratch | path join fake-binary)
    '#!/bin/sh
n=$(((4 + SHADER_SAMPLES) * SHADER_BATCH))
parses=0
draws=0
case "$SHADER_MODE" in parse) parses=$n;; reuse) draws=$n;; parse-draw) parses=$n; draws=$n;; esac
i=0
while [ "$i" -lt "$SHADER_SAMPLES" ]; do
  echo "SHADER_SAMPLE sample=$i elapsed_ns=100"
  i=$((i + 1))
done
echo "SHADER_META mode=$SHADER_MODE warm=4 batch=$SHADER_BATCH samples=$SHADER_SAMPLES parses=$parses draws=$draws checksum=0123456789abcdef"
echo "test result: ok. 1 passed;"
' | save $binary
    ^chmod +x $git $timeout $binary
    let digest = (open --raw $binary | hash sha256)
    let runner = ($env.CURRENT_FILE | path dirname | path join ../bench/shader_eng04.nu | path expand)
    let artifact = ($scratch | path join result.json)
    let raw = ($scratch | path join raw)
    # The source/output isolation guard itself must remain effective.
    let forbidden = ($source | path join forbidden.json)
    let inside = (with-env {PATH: ([$scratch] | append $env.PATH)} {
        do { ^nu $runner --source $source --revision '1111111111111111111111111111111111111111' --binary $binary --sha256 $digest --output $forbidden --raw-dir ($scratch | path join forbidden-raw) --pairs 2 --batch 2 --samples 20 --timeout-seconds 5 --machine synthetic --conditions synthetic } | complete
    })
    assert ($inside.exit_code != 0)
    assert ($inside.stderr | str contains 'output must be new and outside source')
    assert (not ($forbidden | path exists))
    let forbidden_raw = ($source | path join forbidden-raw)
    let inside_raw = (with-env {PATH: ([$scratch] | append $env.PATH)} {
        do { ^nu $runner --source $source --revision '1111111111111111111111111111111111111111' --binary $binary --sha256 $digest --output ($scratch | path join forbidden-raw.json) --raw-dir $forbidden_raw --pairs 2 --batch 2 --samples 20 --timeout-seconds 5 --machine synthetic --conditions synthetic } | complete
    })
    assert ($inside_raw.exit_code != 0)
    assert ($inside_raw.stderr | str contains 'output must be new and outside source')
    assert (not ($forbidden_raw | path exists))
    # Existing symlink ancestors must not turn a new in-source destination into
    # an apparent external one; test output and raw independently.
    let alias = ($scratch | path join source-link)
    ^ln -s $source $alias
    let alias_output = ($alias | path join alias-output.json)
    let alias_out_run = (with-env {PATH: ([$scratch] | append $env.PATH)} {
        do { ^nu $runner --source $source --revision '1111111111111111111111111111111111111111' --binary $binary --sha256 $digest --output $alias_output --raw-dir ($scratch | path join alias-out-raw) --pairs 2 --batch 2 --samples 20 --timeout-seconds 5 --machine synthetic --conditions synthetic } | complete
    })
    assert ($alias_out_run.exit_code != 0)
    assert ($alias_out_run.stderr | str contains 'output must be new and outside source')
    assert (not ($alias_output | path exists))
    let alias_raw = ($alias | path join missing raw)
    let alias_raw_run = (with-env {PATH: ([$scratch] | append $env.PATH)} {
        do { ^nu $runner --source $source --revision '1111111111111111111111111111111111111111' --binary $binary --sha256 $digest --output ($scratch | path join alias-raw.json) --raw-dir $alias_raw --pairs 2 --batch 2 --samples 20 --timeout-seconds 5 --machine synthetic --conditions synthetic } | complete
    })
    assert ($alias_raw_run.exit_code != 0)
    assert ($alias_raw_run.stderr | str contains 'output must be new and outside source')
    assert (not ($alias | path join missing | path exists))
    # `..` after an existing symlink is resolved physically, not lexically:
    # link/../indirect.json lands in source, not beside the link.
    let inner = ($source | path join inner)
    mkdir $inner
    let inner_link = ($scratch | path join inner-link)
    ^ln -s $inner $inner_link
    let indirect = ([$inner_link '..' 'indirect.json'] | path join)
    let indirect_run = (with-env {PATH: ([$scratch] | append $env.PATH)} {
        do { ^nu $runner --source $source --revision '1111111111111111111111111111111111111111' --binary $binary --sha256 $digest --output $indirect --raw-dir ($scratch | path join indirect-raw) --pairs 2 --batch 2 --samples 20 --timeout-seconds 5 --machine synthetic --conditions synthetic } | complete
    })
    assert ($indirect_run.exit_code != 0)
    assert ($indirect_run.stderr | str contains 'output must be new and outside source')
    assert (not ($source | path join indirect.json | path exists))
    # Dangling or looping links and traversal through a nonexistent parent are
    # rejected before creating either output or invoking a child process.
    let broken = ($scratch | path join broken)
    let looping = ($scratch | path join looping)
    ^ln -s ($scratch | path join absent-target) $broken
    ^ln -s $looping $looping
    for bad in [($broken | path join out.json) ($looping | path join out.json) ($binary | path join out.json) ([$scratch absent '..' out.json] | path join)] {
        let bad_raw = ($scratch | path join $"bad-raw-(random uuid)")
        let invalid = (with-env {PATH: ([$scratch] | append $env.PATH)} {
            do { ^nu $runner --source $source --revision '1111111111111111111111111111111111111111' --binary $binary --sha256 $digest --output $bad --raw-dir $bad_raw --pairs 2 --batch 2 --samples 20 --timeout-seconds 5 --machine synthetic --conditions synthetic } | complete
        })
        assert ($invalid.exit_code != 0)
        assert ($invalid.stderr | str contains 'cannot resolve output path')
        assert (not ($bad_raw | path exists))
    }
    # Existing external symlinks are valid, including a new nested raw folder.
    let outside = ($scratch | path join source-neighbor)
    mkdir $outside
    let outside_link = ($scratch | path join outside-link)
    ^ln -s ($outside | path expand) $outside_link
    let outside_output = ($outside_link | path join result.json)
    let outside_raw = ($outside_link | path join nested raw)
    let valid = (with-env {PATH: ([$scratch] | append $env.PATH)} {
        do { ^nu $runner --source $source --revision '1111111111111111111111111111111111111111' --binary $binary --sha256 $digest --output $outside_output --raw-dir $outside_raw --pairs 2 --batch 2 --samples 20 --timeout-seconds 5 --machine synthetic --conditions synthetic } | complete
    })
    if $valid.exit_code != 0 { error make {msg: $"external alias rejected: ($valid.stderr)"} }
    assert ($outside | path join result.json | path exists)
    assert ($outside | path join nested raw '0-reuse.json' | path exists)
    let existing = ($outside | path join result.json)
    let existing_before = (open --raw $existing | hash sha256)
    let already = (with-env {PATH: ([$scratch] | append $env.PATH)} {
        do { ^nu $runner --source $source --revision '1111111111111111111111111111111111111111' --binary $binary --sha256 $digest --output $existing --raw-dir ($scratch | path join existing-raw) --pairs 2 --batch 2 --samples 20 --timeout-seconds 5 --machine synthetic --conditions synthetic } | complete
    })
    assert ($already.exit_code != 0)
    assert ($already.stderr | str contains 'output must be new and outside source')
    assert equal (open --raw $existing | hash sha256) $existing_before
    let relative = (with-env {PATH: ([$scratch] | append $env.PATH)} {
        cd $outside
        do { ^nu $runner --source $source --revision '1111111111111111111111111111111111111111' --binary $binary --sha256 $digest --output '../relative.json' --raw-dir '../relative-raw' --pairs 2 --batch 2 --samples 20 --timeout-seconds 5 --machine synthetic --conditions synthetic } | complete
    })
    if $relative.exit_code != 0 { error make {msg: $"relative external path rejected: ($relative.stderr)"} }
    assert ($scratch | path join relative.json | path exists)
    let r = (with-env {PATH: ([$scratch] | append $env.PATH)} {
        do { ^nu $runner --source $source --revision '1111111111111111111111111111111111111111' --binary $binary --sha256 $digest --output $artifact --raw-dir $raw --pairs 2 --batch 2 --samples 20 --timeout-seconds 5 --machine synthetic --conditions synthetic } | complete
    })
    if $r.exit_code != 0 { error make {msg: $"synthetic ENG-04 driver failed: ($r.stderr)"} }
    let report = (open $artifact)
    assert equal ($report.runs | get mode) [reuse parse parse-draw parse-draw parse reuse]
    assert equal ($report.runs | length) 6
    assert equal ($report.summary.paired_parse_draw_over_reuse_median) 1
    let failed = ($scratch | path join failed-binary)
    '#!/bin/sh
echo synthetic-error >&2
exit 7
' | save $failed
    ^chmod +x $failed
    let failed_digest = (open --raw $failed | hash sha256)
    let failed_raw = ($scratch | path join failure-raw)
    let failure = (with-env {PATH: ([$scratch] | append $env.PATH)} {
        do { ^nu $runner --source $source --revision '1111111111111111111111111111111111111111' --binary $failed --sha256 $failed_digest --output ($scratch | path join failure.json) --raw-dir $failed_raw --pairs 2 --batch 2 --samples 20 --timeout-seconds 5 --machine synthetic --conditions synthetic } | complete
    })
    assert ($failure.exit_code != 0)
    let receipt = (open ($failed_raw | path join '0-reuse.json'))
    assert equal $receipt.exit_code 7
    assert ($receipt.stderr | str contains 'synthetic-error')
    let bad_hash = (with-env {PATH: ([$scratch] | append $env.PATH)} {
        do { ^nu $runner --source $source --revision '1111111111111111111111111111111111111111' --binary $binary --sha256 ('0' | fill -a right -w 64 -c '0') --output ($scratch | path join drift.json) --raw-dir ($scratch | path join drift-raw) --pairs 2 --batch 2 --samples 20 --timeout-seconds 5 --machine synthetic --conditions synthetic } | complete
    })
    assert ($bad_hash.exit_code != 0)
    assert ($bad_hash.stderr | str contains 'binary hash mismatch')
    assert (not (($scratch | path join drift-raw) | path exists))
    print 'ENG-04 parse, counters, samples, AB/BA process flow, failure receipts and hash rejection: synthetic pass'
}

#!/usr/bin/env nu
use std/assert
use ../bench/w9_plus_gate.nu [parse-cost parse-stack require-binary summarize audit]

const COST_CASES = [small damage large crop opaque clear-small clear-large]
const STACK_CASES = [small damage large crop shaped]
const TEST = (path self)

def rejects [f: closure] { assert (try { do $f; false } catch { true }) }

def cost [case: string = small, arm: string = base, runtime: bool = false, text: bool = false] {
    let witness = (if $case in [clear-small clear-large] { 'ff000000' } else if $case == 'opaque' { 'ffffffff' } else if $case == 'crop' { if $arm == 'base' { 'ffaeaeae' } else { 'ff7d7d7d' } } else if ($runtime and $case in [small damage]) or $arm == 'fixed' { 'ff808080' } else { 'ffc0c0c0' })
    let meta = $"test w9_plus_cost ... W9_META case=($case) runtime=($runtime) expected=($arm) frames=20 samples=20 feature_text=($text) feature_alloc=($text) allocs=0 bytes=0 witness=($witness) checksum=0123456789abcdef"
    let samples = (0..<20 | each {|i| $"W9_SAMPLE sample=($i) elapsed_ns=(($i + 1) * 200) ns_per_frame=(($i + 1) * 10)" })
    ([$meta] | append $samples | str join "\n")
}

def stack [case: string = small, arm: string = fixed] {
    let witness = (if $case == 'crop' { if $arm == 'base' { 'ffaeaeae' } else { 'ff7d7d7d' } } else if $arm == 'base' { 'ffc0c0c0' } else { 'ff808080' })
    $"test w9_plus_requested_stack ... W9_STACK case=($case) expected=($arm) requested_bytes=65536 feature_text=false feature_alloc=false witness=($witness) completed=1"
}

def main [] {
    let raw = (cost)
    let result = (parse-cost $raw small base false false 20 20)
    assert equal ($result.samples_ns_per_frame | length) 20
    assert equal ($result.samples_ns_per_frame | get 18) 190
    parse-cost (cost crop fixed false false) crop fixed false false 20 20 | ignore
    parse-cost (cost small base true true) small base true true 20 20 | ignore
    rejects { parse-cost ($raw | str replace 'sample=9' 'sample=8') small base false false 20 20 | ignore }
    rejects { parse-cost ($raw | str replace 'ns_per_frame=100' 'ns_per_frame=101') small base false false 20 20 | ignore }
    rejects { parse-cost ($raw | str replace 'witness=ffc0c0c0' 'witness=ff808080') small base false false 20 20 | ignore }
    rejects { parse-cost ($raw | str replace 'allocs=0' 'allocs=1') small base false false 20 20 | ignore }
    rejects { parse-cost ($raw | str replace 'feature_text=false' 'feature_text=true') small base false false 20 20 | ignore }
    parse-stack (stack) small fixed false 65536 | ignore
    rejects { parse-stack ((stack) | str replace 'completed=1' 'completed=0') small fixed false 65536 | ignore }
    rejects { parse-stack ((stack) | str replace 'requested_bytes=65536' 'requested_bytes=32768') small fixed false 65536 | ignore }
    let hash = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'
    mut runs = []
    for case in $COST_CASES {
        for pair in 0..<2 {
            for arm in (if $pair == 0 { [base fixed] } else { [fixed base] }) {
                let stdout = $"(cost $case $arm)\ntest result: ok. 1 passed;"
                let r = {binary_sha256: $hash stdout: $stdout stderr: '' exit_code: 0}
                $runs = ($runs | append {case: $case pair: $pair arm: $arm receipt: $r result: (parse-cost $stdout $case $arm false false 20 20)})
            }
        }
    }
    mut stacks = []
    for case in $STACK_CASES {
        for arm in [base fixed] {
            let stdout = $"(stack $case $arm)\ntest result: ok. 1 passed;"
            $stacks = ($stacks | append {case: $case requested_bytes: 65536 arm: $arm status: completed receipt: {binary_sha256: $hash stdout: $stdout stderr: '' exit_code: 0}})
        }
    }
    let a = {schema: 1 pairs: 2 frames: 20 samples: 20 runtime: false text: false stack_budget_requested_bytes: 65536 stack_sizes_requested: [65536] stack_budget_completed: true executable_sha256: {cost: {base: $hash fixed: $hash} stack: {base: $hash fixed: $hash}} runs: $runs stack: $stacks summary: (summarize $runs 2)}
    audit $a
    assert equal $a.summary.small.base_p95_ns 190
    rejects { audit ($a | upsert summary.small.base_p95_ns 191) }
    rejects { audit ($a | upsert runs.0.receipt.binary_sha256 'bad') }
    rejects { audit ($a | upsert stack.0.status timeout) }
    let timed_out = ($a | upsert stack.0.receipt.exit_code 124 | upsert stack.0.status timeout | upsert stack_budget_completed false)
    audit $timed_out
    rejects { audit ($timed_out | upsert stack_budget_completed true) }
    rejects { audit ($a | upsert runs.2.pair 0) }
    let temp = ($env.TMPDIR? | default '/tmp')
    let file = ($temp | path join $"w9-plus-hash-test-(random uuid)")
    'synthetic-binary' | save $file
    let hash = (open --raw $file | hash sha256)
    require-binary $file $hash
    'changed' | save -f $file
    rejects { require-binary $file $hash }

    # Full runner with synthetic processes, fake Git and fake timeout: no drawing or timings.
    let scratch = ($temp | path join $"w9-plus-runner-test-(random uuid)"); mkdir $scratch
    let fake_timeout = ($scratch | path join 'timeout')
    '#!/bin/sh
if [ "$1" = --version ]; then echo "timeout (GNU coreutils) synthetic"; exit 0; fi
shift 3
exec "$@"
' | save $fake_timeout
    let fake_git = ($scratch | path join 'git')
    '#!/bin/sh
if [ "$3" = status ]; then printf "?? crates/sumie/tests/w9_plus_bench.rs\\n?? crates/sumie/tests/w9_plus_stack.rs\\n"; exit 0; fi
if [ "$4" = --show-toplevel ]; then echo "$2"; exit 0; fi
case "$2" in */base) echo 1111111111111111111111111111111111111111;; *) echo 2222222222222222222222222222222222222222;; esac
' | save $fake_git
    ^chmod +x $fake_timeout $fake_git
    let base = ($scratch | path join base); let fixed = ($scratch | path join fixed)
    for tree in [$base $fixed] {
        mkdir ($tree | path join crates sumie tests)
        'same-lock' | save ($tree | path join Cargo.lock)
        'same-cost' | save ($tree | path join crates sumie tests w9_plus_bench.rs)
        'same-stack' | save ($tree | path join crates sumie tests w9_plus_stack.rs)
    }
    let branches = ($COST_CASES | each {|case| [base fixed] | each {|arm| $"($arm):($case)\) cat <<COST\n(cost $case $arm)\nCOST\n;;" } } | flatten | str join "\n")
    let stack_branches = ($STACK_CASES | each {|case| [base fixed] | each {|arm| $"($arm):($case)\) cat <<STACK\n(stack $case $arm)\nSTACK\n;;" } } | flatten | str join "\n")
    let fake = ($scratch | path join 'fake-binary')
    $'#!/bin/sh
if [ -n "$W9_STACK_BYTES" ]; then
case "$W9_EXPECT:$W9_CASE" in
($stack_branches)
esac
else
case "$W9_EXPECT:$W9_CASE" in
($branches)
esac
fi
echo "test result: ok. 1 passed;"
' | save $fake
    ^chmod +x $fake
    let digest = (open --raw $fake | hash sha256)
    let script = ($TEST | path dirname | path join '../bench/w9_plus_gate.nu' | path expand)
    let artifact = ($scratch | path join result.json); let rawdir = ($scratch | path join raw)
    let driver = (with-env {PATH: ([$scratch] | append $env.PATH)} { do { ^nu $script --base-source $base --base-revision '1111111111111111111111111111111111111111' --base-cost $fake --base-cost-sha $digest --base-stack $fake --base-stack-sha $digest --fixed-source $fixed --fixed-revision '2222222222222222222222222222222222222222' --fixed-cost $fake --fixed-cost-sha $digest --fixed-stack $fake --fixed-stack-sha $digest --output $artifact --raw-dir $rawdir --stack-budget 65536 --stack-sizes '65536' --pairs 2 --frames 20 --samples 20 --timeout 5 --build synthetic --machine synthetic --conditions synthetic } | complete })
    if $driver.exit_code != 0 { error make {msg: $"synthetic W9 driver failed: ($driver.stderr)"} }
    let produced = (open $artifact)
    audit $produced
    assert $produced.stack_budget_completed
    assert equal ($produced.runs | length) 28
    assert equal ($produced.stack | length) 10
    let replay = (do { ^nu $script --audit $artifact } | complete)
    if $replay.exit_code != 0 { error make {msg: $"synthetic W9 audit CLI failed: ($replay.stderr)"} }
    print 'W9 Plus cost, stack, feature, allocation, witness, binary and synthetic runner: pass'
}

#!/usr/bin/env nu
# Matched, process-isolated Plus cost and requested-stack probe; no build is performed.
const COST_CASES = [small damage large crop opaque clear-small clear-large]
const STACK_CASES = [small damage large crop shaped]
const SCRIPT = (path self)
def fail [s: string] { error make {msg: $"W9 Plus: ($s)"} }
def cmd [name: string, args: list<string>] {
    let r = (do { ^$name ...$args } | complete)
    if $r.exit_code != 0 { fail $"($name) failed: ($r.stderr)" }
    $r.stdout | str trim
}
def natural [s: string] {
    if $s !~ '^\d+$' { fail 'invalid nonnegative integer' }
    try { $s | into int } catch { fail 'integer overflow' }
}
def fields [line: string] {
    mut out = {}
    for item in ($line | split row ' ' | skip 1 | where {|x| not ($x | is-empty) }) {
        let pair = ($item | split row '=')
        if ($pair | length) != 2 or ($pair.0 in ($out | columns)) or ($pair.0 | is-empty) or ($pair.1 | is-empty) { fail 'duplicate or invalid field' }
        $out = ($out | insert $pair.0 $pair.1)
    }
    $out
}
def select-record [line: string, prefix: string] {
    let i = ($line | str index-of $prefix)
    if $i < 0 { null } else { fields ($line | str substring $i..) }
}
def check-success [r: record] {
    if $r.exit_code != 0 or $r.stdout !~ 'test result: ok\. 1 passed;' or (($r.stdout + $r.stderr) | str contains 'SKIPPED:') { fail 'cost process failed, skipped or did not run exactly one test' }
}
def expected-witness [case: string, arm: string, runtime: bool] {
    if $case in [clear-small clear-large] { 'ff000000' } else if $case == 'opaque' { 'ffffffff' } else if $case == 'crop' { if $arm == 'base' { 'ffaeaeae' } else { 'ff7d7d7d' } } else if $runtime and $case in [small damage] { 'ff808080' } else if $arm == 'base' { 'ffc0c0c0' } else { 'ff808080' }
}

# Validate every batch and its independently specified witness before using timing samples.
export def parse-cost [output: string, case: string, arm: string, runtime: bool, text: bool, frames: int, samples: int] {
    mut metas = []; mut timings = []
    for line in ($output | lines) {
        let meta = (select-record $line 'W9_META ')
        if $meta != null { $metas = ($metas | append $meta); continue }
        let sample = (select-record $line 'W9_SAMPLE ')
        if $sample != null { $timings = ($timings | append $sample) }
    }
    if ($metas | length) != 1 or ($timings | length) != $samples { fail 'missing or duplicated meta/samples' }
    let m = $metas.0
    if ($m | columns | sort) != [allocs bytes case checksum expected feature_alloc feature_text frames runtime samples witness] { fail 'unexpected cost metadata' }
    if $m.case != $case or $m.expected != $arm or $m.runtime != ($runtime | into string) or $m.feature_text != ($text | into string) or $m.feature_alloc != ($text | into string) or (natural $m.frames) != $frames or (natural $m.samples) != $samples or $m.witness != (expected-witness $case $arm $runtime) or $m.checksum !~ '^[0-9a-f]{16}$' { fail 'mismatched fixture, feature, witness or checksum' }
    let allocs = (natural $m.allocs); let bytes = (natural $m.bytes)
    if not $text and ($allocs != 0 or $bytes != 0) { fail 'no-alloc path allocated during the measured draw' }
    let per_frame = ($timings | enumerate | each {|item|
        let x = $item.item
        if ($x | columns | sort) != [elapsed_ns ns_per_frame sample] or (natural $x.sample) != $item.index { fail 'sample fields or order' }
        let elapsed = (natural $x.elapsed_ns); let per = (natural $x.ns_per_frame)
        if $elapsed <= 0 or $per <= 0 or $per != ($elapsed // $frames) { fail 'invalid timing' }
        $per
    })
    {meta: $m samples_ns_per_frame: $per_frame}
}

export def parse-stack [output: string, case: string, arm: string, text: bool, requested: int] {
    let lines = ($output | lines | each {|line| select-record $line 'W9_STACK ' } | where {|x| $x != null })
    if ($lines | length) != 1 { fail 'missing or duplicated completed-stack record' }
    let r = $lines.0
    if ($r | columns | sort) != [case completed expected feature_alloc feature_text requested_bytes witness] or $r.case != $case or $r.expected != $arm or $r.completed != '1' or $r.feature_text != ($text | into string) or $r.feature_alloc != ($text | into string) or (natural $r.requested_bytes) != $requested or $r.witness != (expected-witness $case $arm false) { fail 'invalid stack receipt' }
    $r
}

def p95 [xs: list<int>] { let n = ($xs | length); $xs | sort | get ((($n * 95 + 99) // 100) - 1) }
def sha [path: path] { open --raw $path | hash sha256 }

export def summarize [runs: list, pairs: int] {
    mut summary = {}
    for case in $COST_CASES {
        let rows = ($runs | where case == $case)
        let a_runs = ($rows | where arm == base); let b_runs = ($rows | where arm == fixed)
        let med_a = ($a_runs | each {|r| $r.result.samples_ns_per_frame | math median }); let med_b = ($b_runs | each {|r| $r.result.samples_ns_per_frame | math median })
        let p_a = ($a_runs | each {|r| p95 $r.result.samples_ns_per_frame }); let p_b = ($b_runs | each {|r| p95 $r.result.samples_ns_per_frame })
        let paired = (0..<$pairs | each {|i| ($med_b | get $i) / ($med_a | get $i) })
        $summary = ($summary | insert $case {base_median_ns: ($med_a | math median), fixed_median_ns: ($med_b | math median), base_p95_ns: ($p_a | math median), fixed_p95_ns: ($p_b | math median), fixed_over_base_paired: ($paired | math median)})
    }
    $summary
}

def stack-status [receipt: record, case: string, arm: string, text: bool, size: int] {
    if $receipt.exit_code == 0 {
        check-success $receipt
        parse-stack $receipt.stdout $case $arm $text $size | ignore
        'completed'
    } else if $receipt.exit_code == 124 { 'timeout' } else if (($receipt.stderr | str lowercase) | str contains 'stack overflow') { 'reported-stack-overflow' } else { 'failed-unknown' }
}

# Independent self-consistency audit, not authentication of the binary or stored output.
export def audit [a: record] {
    if $a.schema != 1 or $a.pairs < 2 or ($a.pairs mod 2) != 0 or $a.samples < 20 or $a.frames < 1 or $a.stack_budget_requested_bytes not-in $a.stack_sizes_requested { fail 'invalid artifact configuration' }
    if ($a.runs | length) != (($COST_CASES | length) * $a.pairs * 2) or ($a.stack | length) != (($STACK_CASES | length) * ($a.stack_sizes_requested | length) * 2) { fail 'missing cost or stack processes' }
    mut i = 0; mut checks = {}
    for case in $COST_CASES {
        for pair in 0..<$a.pairs {
            let order = (if ($pair mod 2) == 0 { [base fixed] } else { [fixed base] })
            for arm in $order {
                let item = ($a.runs | get $i); $i = ($i + 1)
                if $item.case != $case or $item.pair != $pair or $item.arm != $arm or $item.receipt.binary_sha256 != ($a.executable_sha256.cost | get $arm) { fail 'cost order or binary mismatch' }
                check-success $item.receipt
                let parsed = (parse-cost $item.receipt.stdout $case $arm $a.runtime $a.text $a.frames $a.samples)
                if $parsed != $item.result { fail 'cost parsed data mismatch' }
                let key = $"($case)-($arm)"
                if $key in ($checks | columns) and ($checks | get $key) != $parsed.meta.checksum { fail 'cost checksum changed between processes' }
                $checks = ($checks | upsert $key $parsed.meta.checksum)
            }
        }
    }
    mut i = 0
    for case in $STACK_CASES {
        for size in $a.stack_sizes_requested {
            for arm in [base fixed] {
                let item = ($a.stack | get $i); $i = ($i + 1)
                if $item.case != $case or $item.requested_bytes != $size or $item.arm != $arm or $item.receipt.binary_sha256 != ($a.executable_sha256.stack | get $arm) { fail 'stack order or binary mismatch' }
                if (stack-status $item.receipt $case $arm $a.text $size) != $item.status { fail 'stack status mismatch' }
            }
        }
    }
    let budget = ($a.stack | where requested_bytes == $a.stack_budget_requested_bytes)
    let complete = (($budget | length) == (($STACK_CASES | length) * 2)) and ($budget | all {|r| $r.status == 'completed' })
    if $complete != $a.stack_budget_completed or (summarize $a.runs $a.pairs) != $a.summary { fail 'budget or summary mismatch' }
}
export def require-binary [binary: path, expected: string] { if (sha $binary) != $expected { fail 'binary hash changed' } }
def fingerprint [source: path, revision: string] {
    if (cmd git ['-C' $source 'rev-parse' '--show-toplevel'] | path expand) != ($source | path expand) { fail 'source is not a worktree root' }
    let actual = (cmd git ['-C' $source 'rev-parse' '--verify' 'HEAD^{commit}'])
    if $actual != $revision { fail 'source revision mismatch' }
    let status = (cmd git ['-C' $source 'status' '--porcelain=v1' '--untracked-files=all'] | lines | sort)
    if $status != ['?? crates/sumie/tests/w9_plus_bench.rs' '?? crates/sumie/tests/w9_plus_stack.rs'] { fail 'source must be clean except the two identical untracked test fixtures' }
    {revision: $actual lock_sha256: (sha ($source | path join 'Cargo.lock')), cost_fixture_sha256: (sha ($source | path join 'crates/sumie/tests/w9_plus_bench.rs')), stack_fixture_sha256: (sha ($source | path join 'crates/sumie/tests/w9_plus_stack.rs'))}
}

def load-before [] {
    if not ('/proc/loadavg' | path exists) { return null }
    let rows = (open --raw '/proc/loadavg' | split row ' ' | first 3)
    if ($rows | length) != 3 { return null }
    try { $rows | each {|x| $x | into float } } catch { null }
}

def run-child [binary: path, expected_sha: string, args: list<string>, envs: record, timeout: int, raw: path] {
    require-binary $binary $expected_sha
    let started = (date now | date to-timezone UTC | format date '%+')
    let load = (load-before)
    let r = (with-env $envs { do { ^timeout '--signal=TERM' '--kill-after=5s' $"($timeout)s" $binary ...$args } | complete })
    let receipt = ($r | merge {binary_sha256: $expected_sha argv: ([$binary] | append $args) env: $envs started_utc: $started load_before: $load})
    $receipt | to json --indent 2 | save $raw
    require-binary $binary $expected_sha
    $receipt
}

def main [
    --base-source: path --base-revision: string --base-cost: path --base-cost-sha: string --base-stack: path --base-stack-sha: string
    --fixed-source: path --fixed-revision: string --fixed-cost: path --fixed-cost-sha: string --fixed-stack: path --fixed-stack-sha: string
    --output: path --raw-dir: path --stack-budget: int --stack-sizes: string = '32768,65536,131072,262144'
    --pairs: int = 10 --frames: int = 20 --samples: int = 20 --timeout: int = 180 --text --runtime
    --build: string --machine: string --conditions: string --audit: path
] {
    if $audit != null { let a = (open $audit); audit $a; print 'PASS: audited W9 raw cost and stack receipts'; return }
    let needed = [$base_source $base_revision $base_cost $base_cost_sha $base_stack $base_stack_sha $fixed_source $fixed_revision $fixed_cost $fixed_cost_sha $fixed_stack $fixed_stack_sha $output $raw_dir $stack_budget $build $machine $conditions]
    if ($needed | any {|x| $x == null }) { fail 'required flags missing; see --help' }
    if $pairs < 2 or ($pairs mod 2) != 0 or $frames < 1 or $samples < 20 or $timeout < 1 or $stack_budget < 32768 or $stack_budget > 8388608 or ($runtime and not $text) { fail 'invalid counts, stack budget or features' }
    for digest in [$base_cost_sha $base_stack_sha $fixed_cost_sha $fixed_stack_sha] { if $digest !~ '^[0-9a-f]{64}$' { fail 'invalid binary hash' } }
    for revision in [$base_revision $fixed_revision] { if $revision !~ '^[0-9a-f]{40}$' { fail 'invalid revision' } }
    if (($build | str trim | is-empty) or ($machine | str trim | is-empty) or ($conditions | str trim | is-empty)) { fail 'build, machine and conditions are required' }
    if ((which timeout | length) == 0) or not ((cmd timeout ['--version']) | str contains 'GNU coreutils') { fail 'GNU timeout required' }
    let out = ($output | path expand); let raw = ($raw_dir | path expand)
    let a = ($base_source | path expand); let b = ($fixed_source | path expand)
    if ($out | path exists) or ($raw | path exists) or ($out | str starts-with $"($a)/") or ($out | str starts-with $"($b)/") or ($raw | str starts-with $"($a)/") or ($raw | str starts-with $"($b)/") { fail 'output must be new and outside source trees' }
    let sources = {base: $a fixed: $b}; let revisions = {base: $base_revision fixed: $fixed_revision}
    let cost_bins = {base: ($base_cost | path expand) fixed: ($fixed_cost | path expand)}
    let cost_hashes = {base: $base_cost_sha fixed: $fixed_cost_sha}
    let stack_bins = {base: ($base_stack | path expand) fixed: ($fixed_stack | path expand)}
    let stack_hashes = {base: $base_stack_sha fixed: $fixed_stack_sha}
    let runner_hash = (sha $SCRIPT)
    let before_a = (fingerprint $a $base_revision); let before_b = (fingerprint $b $fixed_revision)
    for field in [lock_sha256 cost_fixture_sha256 stack_fixture_sha256] { if ($before_a | get $field) != ($before_b | get $field) { fail $"arms differ in ($field)" } }
    for arm in [base fixed] { require-binary ($cost_bins | get $arm) ($cost_hashes | get $arm); require-binary ($stack_bins | get $arm) ($stack_hashes | get $arm) }
    let sizes = ($stack_sizes | split row ',' | each {|x| natural $x } | append $stack_budget | uniq | sort)
    if ($sizes | any {|x| $x < 32768 or $x > 8388608 }) { fail 'requested stack sizes must be 32 KiB..8 MiB' }
    mkdir $raw
    mut runs = []; mut reference = {}
    for case in $COST_CASES {
        for pair in 0..<$pairs {
            let order = (if ($pair mod 2) == 0 { [base fixed] } else { [fixed base] })
            for arm in $order {
                let envs = {W9_CASE: $case W9_EXPECT: $arm W9_RUNTIME: (if $runtime { '1' } else { '0' }) W9_FRAMES: ($frames | into string) W9_SAMPLES: ($samples | into string)}
                let r = (run-child ($cost_bins | get $arm) ($cost_hashes | get $arm) ['--exact' 'w9_plus_cost' '--ignored' '--nocapture' '--test-threads=1'] $envs $timeout ($raw | path join $"cost-($case)-($pair)-($arm).json"))
                check-success $r
                let parsed = (parse-cost $r.stdout $case $arm $runtime $text $frames $samples)
                let key = $"($case)-($arm)"
                if $key in ($reference | columns) and ($reference | get $key) != $parsed.meta.checksum { fail 'image changed between processes' }
                $reference = ($reference | upsert $key $parsed.meta.checksum)
                $runs = ($runs | append {case: $case pair: $pair arm: $arm result: $parsed receipt: $r})
            }
        }
    }
    mut stack = []
    for case in $STACK_CASES {
        for size in $sizes {
            for arm in [base fixed] {
                let envs = {W9_CASE: $case W9_EXPECT: $arm W9_STACK_BYTES: ($size | into string)}
                let r = (run-child ($stack_bins | get $arm) ($stack_hashes | get $arm) ['--exact' 'w9_plus_requested_stack' '--ignored' '--nocapture' '--test-threads=1'] $envs $timeout ($raw | path join $"stack-($case)-($size)-($arm).json"))
                let status = (stack-status $r $case $arm $text $size)
                $stack = ($stack | append {case: $case requested_bytes: $size arm: $arm status: $status receipt: $r})
            }
        }
    }
    if (fingerprint $a $base_revision) != $before_a or (fingerprint $b $fixed_revision) != $before_b or (sha $SCRIPT) != $runner_hash { fail 'source or runner changed during run' }
    for arm in [base fixed] { require-binary ($cost_bins | get $arm) ($cost_hashes | get $arm); require-binary ($stack_bins | get $arm) ($stack_hashes | get $arm) }
    let summary = (summarize $runs $pairs)
    let budget = ($stack | where requested_bytes == $stack_budget)
    let budget_completed = (($budget | length) == (($STACK_CASES | length) * 2)) and ($budget | all {|r| $r.status == 'completed' })
    let artifact = {schema: 1 benchmark: 'W9 Plus completed CPU offscreen draw; not display latency' sources: {base: $before_a fixed: $before_b} executable_sha256: {cost: $cost_hashes stack: $stack_hashes} runner_sha256: $runner_hash build: $build machine: $machine conditions: $conditions rustc: (cmd rustc ['-Vv']) nushell: (version | get version) text: $text runtime: $runtime frames: $frames samples: $samples pairs: $pairs stack_budget_requested_bytes: $stack_budget stack_sizes_requested: $sizes stack_budget_completed: $budget_completed summary: $summary runs: $runs stack: $stack}
    audit $artifact
    $artifact | to json --indent 2 | save $out
    print ($artifact | select stack_budget_completed summary | to json --indent 2)
}

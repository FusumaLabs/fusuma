#!/usr/bin/env nu
# Matched process-isolated TextShader workloads. No build is performed.
def fail [s: string] { error make {msg: $"ENG-04: ($s)"} }
def sha [p: path] { open --raw $p | hash sha256 }
def command-output [cmd: string, args: list<string>] {
    let r = (do { ^$cmd ...$args } | complete)
    if $r.exit_code != 0 { fail $"($cmd) failed: ($r.stderr)" }
    $r.stdout | str trim
}
def num [s: string] {
    if $s !~ '^\d+$' { fail 'invalid integer' }
    try { $s | into int } catch { fail 'integer overflow' }
}
def fields [line: string, marker: string] {
    let i = ($line | str index-of $marker)
    if $i < 0 { return null }
    mut out = {}
    for item in ($line | str substring ($i + ($marker | str length)).. | split row ' ') {
        if ($item | is-empty) { continue }
        let pair = ($item | split row '=')
        if ($pair | length) != 2 or $pair.0 in ($out | columns) { fail 'invalid or duplicate field' }
        $out = ($out | insert $pair.0 $pair.1)
    }
    $out
}

# Parse the raw output, validating counts and ordered samples before reporting any timing.
export def parse [stdout: string, mode: string, batch: int, samples: int] {
    let meta = ($stdout | lines | each {|line| fields $line 'SHADER_META ' } | where {|x| $x != null })
    let rows = ($stdout | lines | each {|line| fields $line 'SHADER_SAMPLE ' } | where {|x| $x != null })
    if ($meta | length) != 1 or ($rows | length) != $samples { fail 'wrong record count' }
    let m = $meta.0
    if ($m | columns | sort) != [batch checksum draws mode parses samples warm] { fail 'wrong metadata fields' }
    let n = (4 + $samples) * $batch
    let parses = (if $mode in [parse parse-draw] { $n } else { 0 })
    let draws = (if $mode in [reuse parse-draw] { $n } else { 0 })
    if $m.mode != $mode or (num $m.warm) != 4 or (num $m.batch) != $batch or (num $m.samples) != $samples or (num $m.parses) != $parses or (num $m.draws) != $draws or $m.checksum !~ '^[0-9a-f]{16}$' { fail 'invalid workload receipt' }
    let times = ($rows | enumerate | each {|r|
        if ($r.item | columns | sort) != [elapsed_ns sample] or (num $r.item.sample) != $r.index { fail 'sample order or fields' }
        let ns = (num $r.item.elapsed_ns)
        if $ns <= 0 { fail 'nonpositive sample' }
        $ns / $batch
    })
    {checksum: $m.checksum ns_per_operation: $times}
}
def p95 [xs: list] { let n = ($xs | length); $xs | sort | get ((($n * 95 + 99) // 100) - 1) }
export def summarize [rows: list] {
    mut result = {}
    for mode in [parse reuse parse-draw] {
        let selected = ($rows | where mode == $mode)
        if ($selected | is-empty) { fail 'missing mode' }
        let medians = ($selected | each {|r| $r.result.ns_per_operation | math median })
        let tails = ($selected | each {|r| p95 $r.result.ns_per_operation })
        $result = ($result | insert $mode {median_of_medians_ns: ($medians | math median), median_of_p95_ns: ($tails | math median)})
    }
    let pairs = ($rows | get pair | uniq | sort)
    let ratios = ($pairs | each {|pair|
        let a = ($rows | where pair == $pair | where mode == reuse)
        let b = ($rows | where pair == $pair | where mode == parse-draw)
        if ($a | length) != 1 or ($b | length) != 1 { fail 'invalid pair' }
        ($b.0.result.ns_per_operation | math median) / ($a.0.result.ns_per_operation | math median)
    })
    $result | insert paired_parse_draw_over_reuse_median ($ratios | math median)
}
# Resolve each existing component before appending missing components. A plain
# `path expand` leaves symlinked ancestors unresolved when the leaf is absent.
# This is a preflight, not an atomic defense against concurrent path replacement;
# run with operator-owned source and output directories.
def new-path [value: string] {
    let parts = ($value | path split)
    if ($parts | is-empty) { fail 'invalid output path' }
    mut base = (pwd | path expand --strict)
    mut missing = []
    for item in ($parts | enumerate) {
        let part = $item.item
        if $part == '/' and $item.index == 0 {
            $base = '/'
        } else if $part == '~' and $item.index == 0 {
            $base = ('~' | path expand --strict)
        } else if $part == '.' {
            continue
        } else if $part == '..' {
            # Traversal through a nonexistent component is ambiguous and must
            # not be normalized into a seemingly safe destination.
            if ($missing | is-not-empty) { fail 'cannot resolve output path' }
            $base = ($base | path dirname)
        } else if ($missing | is-not-empty) {
            $missing = ($missing | append $part)
        } else {
            if ($base | path type) != 'dir' { fail 'cannot resolve output path' }
            let next = ([$base $part] | path join)
            if ($next | path type) == null {
                $missing = ($missing | append $part)
            } else {
                $base = (try { $next | path expand --strict } catch { fail 'cannot resolve output path' })
            }
        }
    }
    if ($missing | is-empty) { fail 'output must be new and outside source' }
    [$base ...$missing] | path join
}
def inside [path: path, root: path] {
    $root == '/' or $path == $root or ($path | str starts-with $"($root)/")
}

def check-source [root: path, revision: string] {
    if (command-output git ['-C' $root 'rev-parse' '--show-toplevel'] | path expand) != ($root | path expand) { fail 'source is not the worktree root' }
    if (command-output git ['-C' $root 'rev-parse' '--verify' 'HEAD^{commit}']) != $revision { fail 'wrong commit' }
    if (command-output git ['-C' $root 'status' '--porcelain=v1' '--untracked-files=all'] | is-not-empty) { fail 'source tree is dirty' }
}
def child [binary: path, digest: string, mode: string, batch: int, samples: int, seconds: int, raw: path] {
    if (sha $binary) != $digest { fail 'binary drift before process' }
    let args = ['shader_parse_execution' '--exact' '--ignored' '--nocapture']
    let receipt = (with-env {SHADER_MODE: $mode, SHADER_BATCH: ($batch | into string), SHADER_SAMPLES: ($samples | into string)} {
        do { ^timeout '--signal=TERM' '--kill-after=5s' $"($seconds)s" $binary ...$args } | complete
    })
    $receipt | merge {mode: $mode, binary_sha256: $digest, argv: ([$binary] | append $args)} | to json --indent 2 | save $raw
    if (sha $binary) != $digest { fail 'binary drift after process' }
    if $receipt.exit_code != 0 or $receipt.stdout !~ 'test result: ok\. 1 passed;' { fail $"($mode) process failed; raw receipt retained" }
    let result = (parse $receipt.stdout $mode $batch $samples)
    {mode: $mode, result: $result, raw: $raw}
}

# Keep destinations as strings: Nushell's `path` argument coercion removes `..`
# before symlink resolution, changing the path that the caller supplied.
def main [--source: path, --revision: string, --binary: path, --sha256: string, --output: string, --raw-dir: string, --pairs: int = 10, --batch: int = 10, --samples: int = 20, --timeout-seconds: int = 180, --machine: string, --conditions: string] {
    let required = [$source $revision $binary $sha256 $output $raw_dir $machine $conditions]
    if ($required | any {|x| $x == null }) { fail 'required flags missing; see --help' }
    if $revision !~ '^[0-9a-f]{40}$' or $sha256 !~ '^[0-9a-f]{64}$' or $pairs < 2 or ($pairs mod 2) != 0 or $batch < 1 or $batch > 1000 or $samples < 20 or $samples > 1000 or $timeout_seconds < 1 { fail 'invalid configuration' }
    if (($machine | str trim | is-empty) or ($conditions | str trim | is-empty)) { fail 'record machine and conditions' }
    if (command-output timeout ['--version']) !~ 'GNU coreutils' { fail 'GNU timeout required' }
    let root = ($source | path expand); let out = (new-path $output); let raw = (new-path $raw_dir); let bin = ($binary | path expand)
    if (inside $out $root) or (inside $raw $root) { fail 'output must be new and outside source' }
    check-source $root $revision
    if (sha $bin) != $sha256 { fail 'binary hash mismatch' }
    mkdir $raw
    mut rows = []
    # Each pair brackets parse-only with AB/BA reuse vs parse+draw processes.
    for pair in 0..<$pairs {
        let order = (if ($pair mod 2) == 0 { [reuse parse parse-draw] } else { [parse-draw parse reuse] })
        for mode in $order {
            let receipt = ($raw | path join $"($pair)-($mode).json")
            $rows = ($rows | append (child $bin $sha256 $mode $batch $samples $timeout_seconds $receipt | insert pair $pair))
        }
    }
    check-source $root $revision
    if (sha $bin) != $sha256 { fail 'binary drift at end' }
    if ($rows | get result.checksum | uniq | length) != 1 { fail 'checksum mismatch across processes' }
    {revision: $revision binary: $bin sha256: $sha256 batch: $batch samples: $samples pairs: $pairs machine: $machine conditions: $conditions runs: $rows summary: (summarize $rows)} | to json --indent 2 | save $out
    print $"ENG-04 receipts: ($out)"
}

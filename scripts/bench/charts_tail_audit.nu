#!/usr/bin/env nu
# Audit existing host observations only; never drives a GPU or qualifies a run.
const STAGES = [scene_ns final_flush_ns copy_record_ns copy_submit_ns blocking_completion_ns]
def fail [s: string] { error make {msg: $"Charts tail audit: ($s)"} }
def fields [line: string] {
    mut row = {}
    for token in ($line | split row ' ' | skip 1 | where {|x| not ($x | is-empty) }) {
        let kv = ($token | split row '=')
        if ($kv | length) != 2 or ($kv.0 | is-empty) or ($kv.1 | is-empty) or $kv.0 in ($row | columns) { fail 'malformed or duplicate field' }
        $row = ($row | insert $kv.0 $kv.1)
    }
    $row
}
def integer [s: string] {
    if $s !~ '^\d+$' { fail 'invalid nonnegative integer' }
    let x = (try { $s | into int } catch { fail 'integer overflow' })
    if $x > 1000000000000 { fail 'integer out of bounds' }
    $x
}
def rank [xs: list<int>, percent: int] {
    $xs | sort | get (((($xs | length) * $percent + 99) // 100) - 1)
}
# `raw` is only the benchmark stdout, not proof of its provenance or successful gates.
export def audit [raw: string, case: string, samples: int] {
    if $case not-in ['0/false/Charts' '1/false/Charts'] or $samples < 1000 or ($samples mod 4) != 0 { fail 'invalid case or sample count' }
    let lines = ($raw | lines | where {|l| $l | str starts-with 'PERF02_HOST_RAW ' })
    if ($lines | length) != (2 * $samples) { fail 'incomplete or duplicate rows' }
    let parsed = ($lines | each {|l|
        let r = (fields $l)
        if ($r | columns | sort) != [blocking_completion_ns case copy_record_ns copy_submit_ns cycle engine engine_position final_flush_ns sample scene_ns] or $r.case != $case or $r.engine not-in [sumie vello] { fail 'unexpected row schema, case or engine' }
        let s = (integer $r.sample); let cycle = (integer $r.cycle); let pos = (integer $r.engine_position)
        if $s >= $samples or $cycle != ($s + 6) { fail 'bad sample or warm cycle' }
        let sumie_first = ($cycle mod 4) in [0 3]
        let expected = (if ($r.engine == 'sumie') == $sumie_first { 0 } else { 1 })
        if $pos != $expected { fail 'bad ABBA position' }
        let intervals = ($STAGES | each {|name| integer ($r | get $name) })
        {engine: $r.engine sample: $s cycle: $cycle position: $pos intervals: $intervals total_ns: ($intervals | math sum)}
    })
    let per_engine = ([sumie vello] | each {|engine|
        let rows = ($parsed | where engine == $engine | sort-by sample)
        if ($rows | length) != $samples or ($rows | get sample) != (0..<$samples | each {|i| $i }) { fail 'missing or duplicated sample' }
        let cutoff = (rank ($rows | get total_ns) 95)
        # Select exactly the top 5%, breaking total ties by sample number.
        # Keep frame identity so correlations can be inspected.
        let tail = ($rows | sort-by total_ns sample | last (($samples + 19) // 20))
        let baseline = (0..<5 | each {|i| rank ($rows | each {|r| $r.intervals | get $i }) 50 })
        let tail_medians = (0..<5 | each {|i| rank ($tail | each {|r| $r.intervals | get $i }) 50 })
        {engine: $engine total_p95_ns: $cutoff baseline_stage_p50_ns: $baseline tail_stage_p50_ns: $tail_medians tail_frames: $tail}
    })
    {case: $case samples_per_engine: $samples stages: $STAGES definition: 'top ceil(n/20) total frames; ties broken by sample; descriptive host intervals, not GPU attribution' engines: $per_engine}
}
def main [input: path, case: string, samples: int] { audit (open --raw $input) $case $samples | to json --indent 2 }

#!/usr/bin/env nu
use std/assert
use ../bench/charts_tail_audit.nu [audit]
def rejects [f: closure] { assert (try { do $f; false } catch { true }) }
def rows [spike: int] {
    mut out = []
    for engine in [sumie vello] {
        for i in 0..<1000 {
            let cycle = ($i + 6)
            let first = ($cycle mod 4) in [0 3]
            let pos = (if ($engine == 'sumie') == $first { 0 } else { 1 })
            let stages = (0..<5 | each {|j| if $engine == 'sumie' and $i >= 950 and $j == $spike { 1000 } else { 10 } })
            $out = ($out | append $"PERF02_HOST_RAW case=1/false/Charts engine=($engine) sample=($i) cycle=($cycle) engine_position=($pos) scene_ns=($stages.0) final_flush_ns=($stages.1) copy_record_ns=($stages.2) copy_submit_ns=($stages.3) blocking_completion_ns=($stages.4)")
        }
    }
    $out | str join "\n"
}
def main [] {
    for stage in 0..<5 {
        let result = (audit (rows $stage) '1/false/Charts' 1000)
        let sumie = $result.engines.0
        assert equal $sumie.total_p95_ns 50
        let spikes = ($sumie.tail_frames | where total_ns == 1040)
        assert equal ($spikes | length) 50
        assert equal ($spikes.0.intervals | get $stage) 1000
        assert equal ($sumie.baseline_stage_p50_ns | get $stage) 10
        assert equal ($sumie.tail_stage_p50_ns | get $stage) 1000
    }
    let input = (rows 4)
    rejects { audit ($input | lines | drop 1 | str join "\n") '1/false/Charts' 1000 | ignore }
    rejects { audit ($input | str replace 'sample=0 cycle=6' 'sample=1 cycle=6') '1/false/Charts' 1000 | ignore }
    rejects { audit ($input | str replace 'engine_position=1' 'engine_position=0') '1/false/Charts' 1000 | ignore }
    rejects { audit ($input | str replace 'scene_ns=10' 'scene_ns=NaN') '1/false/Charts' 1000 | ignore }
    rejects { audit ($input | str replace 'scene_ns=10' 'scene_ns=10 scene_ns=10') '1/false/Charts' 1000 | ignore }
    rejects { audit $input '0/false/Charts' 1000 | ignore }
    rejects { audit $input '1/false/Charts' 4 | ignore }
    print 'Charts host tail auditor: synthetic stage spikes and rejection controls passed'
}

#!/usr/bin/env nu
# A missing or duplicate shard is not evidence. This verifies one run's receipts,
# not the complete eight-week cycle across potentially different revisions.
export def verify [rows: list, head: string, mode: string] {
    let names = [tsubo sumie-core sumie-text-icons sumie-gpu-unit]
    if ($rows | length) != 32 { error make {msg: 'INCOMPLETE: expected 32 profile/lane receipts'} }
    let pairs = ($rows | each {|r| [$r.profile $r.shard] })
    if ($pairs | uniq | length) != 32 { error make {msg: 'INCOMPLETE: duplicate profile/shard receipt'} }
    for r in $rows {
        if $r.head != $head or $r.mode != $mode or $r.profile not-in $names { error make {msg: 'INPUT ERROR: unexpected receipt provenance'} }
        if $r.status not-in ['NO_MUTANTS_SELECTED' 'ALL_SELECTED_CAUGHT'] { error make {msg: 'INCOMPLETE: unknown or failed receipt status'} }
        if ($r.status == 'NO_MUTANTS_SELECTED' and $r.selected != 0) or ($r.status == 'ALL_SELECTED_CAUGHT' and $r.selected < 1) { error make {msg: 'INPUT ERROR: inconsistent selected count'} }
    }
    let shards = ($rows | get shards | uniq)
    let expected_shards = (if $mode == 'schedule' { 64 } else { 8 })
    if $shards != [$expected_shards] { error make {msg: 'INPUT ERROR: shard denominator differs'} }
    let first = ($rows | get shard | math min)
    let last = ($rows | get shard | math max)
    if $first < 1 or $last > $expected_shards or ($last - $first) != 7 { error make {msg: 'INCOMPLETE: expected one contiguous eight-shard block'} }
    for name in $names {
        let actual = ($rows | where profile == $name | get shard | sort)
        if $actual != ($first..$last | each {|x| $x }) { error make {msg: $'INCOMPLETE: ($name) missing a shard'} }
    }
    let total = ($rows | get selected | math sum)
    if $total == 0 { error make {msg: 'NO MUTANTS SELECTED: full matrix provides no mutation evidence'} }
    {status: 'SHARD_BLOCK_COMPLETE', mode: $mode, head: $head, first_shard: $first, last_shard: $last, shards: $expected_shards, selected: $total, empty_shards: ($rows | where status == 'NO_MUTANTS_SELECTED' | length)}
}

def main [dir: path, head: string, mode: string] {
    let paths = (glob ($dir | path join '*' 'provenance.json'))
    let rows = ($paths | each {|path|
        let provenance = (open $path)
        let status_path = ($path | path dirname | path join 'status.json')
        if not ($status_path | path exists) { error make {msg: $'INCOMPLETE: missing ($status_path)'} }
        let status = (open $status_path)
        {head: $provenance.head, mode: $provenance.mode, profile: $provenance.profile.name, shard: $provenance.shard, shards: $provenance.shards, status: $status.status, selected: $status.selected}
    })
    verify $rows $head $mode | to json --indent 2 | print
}

#!/usr/bin/env nu
# Explicit opt-in experiment. It does not replace the ordinary Kani gate.
use kani_tsubo.nu [guard require-verdict]
const ROOT = (path self | path dirname | path join '..' '..' | path expand --strict)

export def partitions [] {
    [
        {name: damage_three_partition_00_03, lo: 0, hi: 3}
        {name: damage_three_partition_04_07, lo: 4, hi: 7}
        {name: damage_three_partition_08_11, lo: 8, hi: 11}
        {name: damage_three_partition_12_15, lo: 12, hi: 15}
    ]
}

def main [expected: string, output: path] {
    let head = (^git -C $ROOT rev-parse HEAD | str trim)
    let status = (^git -C $ROOT status --porcelain --untracked-files=no)
    guard $expected $head $status
    let version = (do { ^cargo kani --version } | complete)
    if $version.exit_code != 0 or not ($version.stdout | str contains '0.69.0') {
        error make {msg: 'ENVIRONMENT UNAVAILABLE: Kani 0.69.0 is required'}
    }
    let out = ($output | path expand)
    if ($out | path exists -n) { error make {msg: 'INPUT ERROR: output directory must not already exist'} }
    mkdir $out
    {source: $head, kani: ($version.stdout | str trim), rustc: (^rustc -Vv), partitions: (partitions), scope: 'experimental bounded partition pilot'} | to json --indent 2 | save ($out | path join provenance.json)
    cd $ROOT
    $env.CARGO_NET_OFFLINE = 'true'
    $env.CARGO_TERM_COLOR = 'never'
    mut failed = []
    for p in (partitions) {
        print $'Proving fusuma-ui::($p.name)'
        let started = (date now)
        let result = (do { ^timeout 600s cargo kani -p fusuma-ui --harness $p.name --no-default-features } | complete)
        let elapsed_ms = (((date now) - $started) / 1ms | into int)
        $result.stdout | ansi strip | save ($out | path join $'($p.name).stdout.log')
        $result.stderr | ansi strip | save ($out | path join $'($p.name).stderr.log')
        let success = (try { require-verdict $result; true } catch { false })
        {harness: $p.name, lo: $p.lo, hi: $p.hi, elapsed_ms: $elapsed_ms, exit_code: $result.exit_code, success: $success} | to json --indent 2 | save ($out | path join $'($p.name).json')
        print --no-newline $result.stdout
        print --stderr --no-newline $result.stderr
        if not $success { $failed = ($failed | append $p.name) }
    }
    if not ($failed | is-empty) { error make {msg: $'KANI PILOT FAILURE: ($failed | str join ", ")'} }
    print 'All four bounded pilot partitions verified. This is not the ordinary Kani gate or release qualification.'
}

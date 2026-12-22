#!/usr/bin/env nu
# Isolated Sumie CPU profiling correctness configurations. No timings, GPU, or
# external fonts. Exact names and result checks prevent zero tests from passing.
use bitmap_32bit.nu [passed]

export def commands []: nothing -> list<record> {
    let prefix = 'cpu::text::tests::'
    let ink = 'ink_query_does_not_change_pixels_and_matches_opaque_draw_bounds'
    let cache = 'cache_counters_track_query_reuse_and_reset_without_flushing'
    [
        {features: text, suite: ink_query_cost, name: $ink}
        {features: bitmap-color, suite: ink_query_cost, name: $ink}
        {features: text-profile, suite: ink_query_cost, name: $cache}
        {features: text-profile, suite: lib, name: $'($prefix)profile_counts_hits_misses_evictions_and_reset_without_flushing'}
        {features: 'text-profile,bitmap-color', suite: ink_query_cost, name: $cache}
        {features: 'text-profile,bitmap-color', suite: lib, name: $'($prefix)profile_counts_transient_bitmaps_and_bitmap_evictions'}
    ] | each {|test|
        let selector = if $test.suite == 'lib' { [--lib] } else { [--test $test.suite] }
        $test | upsert command [cargo test --locked --color never -p sumie --no-default-features --features $test.features ...$selector -- --exact $test.name]
    }
}

def main [] {
    for test in (commands) {
        print $'▶ Q20 ($test.features): ($test.name)'
        let cmd = $test.command
        let result = (do { run-external $cmd.0 ...($cmd | skip 1) } | complete)
        if ($result.stdout | is-not-empty) { print $result.stdout }
        if ($result.stderr | is-not-empty) { print --stderr $result.stderr }
        if $result.exit_code != 0 or not (passed $result.stdout $test.name) {
            print --stderr $'FAILED: ($test.name) under ($test.features) did not execute exactly once and pass'
            exit 1
        }
    }
    print 'Text-profile correctness matrix passed; no timing, GPU or real-font acceptance is implied.'
}

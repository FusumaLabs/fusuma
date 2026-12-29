#!/usr/bin/env nu
# Only Kani's own verdict on every explicitly named harness counts as a proof.
const ROOT = (path self | path dirname | path join '..' '..' | path expand --strict)

export def guard [expected: string, head: string, tracked_status: string] {
    if $expected !~ '^[a-f0-9]{40}$' or $head != $expected {
        error make {msg: 'INPUT ERROR: expected full checkout SHA must equal HEAD'}
    }
    if not ($tracked_status | str trim | is-empty) {
        error make {msg: 'INPUT ERROR: tracked checkout is dirty'}
    }
}

export def require-verdict [r: record] {
    if $r.exit_code != 0 or not ($r.stdout | str contains 'VERIFICATION:- SUCCESSFUL') {
        error make {msg: 'KANI FAILURE: named harness did not return a successful verification'}
    }
}

export def harnesses [] {
    [
        {crate: tsubo, name: tsubo_definite_fill_conservation}
        {crate: tsubo, name: tsubo_definite_fill_eight_tracks}
        {crate: tsubo, name: tsubo_rect_intersection_membership}
        {crate: tsubo, name: tsubo_extended_batch_short_output_atomic}
        {crate: tsubo, name: tsubo_extended_batch_short_scratch_atomic}
        {crate: tsubo, name: tsubo_extended_batch_short_extents_zero_atomic}
        {crate: tsubo, name: tsubo_extended_batch_short_extents_one_atomic}
        {crate: tsubo, name: tsubo_extended_batch_late_invalid_atomic}
        {crate: tsubo, name: tsubo_extended_batch_success_contract}
        {crate: sumie, name: sumie_rgb565_mix_exact}
        {crate: sumie, name: sumie_visible_row_index_bounds}
        {crate: sumie, name: sumie_rgba_blend_opaque_exact}
        {crate: fusuma-ui, name: damage_three_rectangles_coverage_and_bounds, cargo_flags: [--no-default-features], timeout: '900s'}
        {crate: fusuma-ui, name: damage_fifth_disjoint_rect_preserves_coverage, cargo_flags: [--no-default-features]}
        {crate: fusuma-platform-desktop, name: android_utf8_utf16_boundaries_round_trip, cargo_flags: [--no-default-features]}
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
    if ($out | path exists) { error make {msg: 'INPUT ERROR: output directory must not already exist'} }
    mkdir $out
    let metadata = {source: $head, kani: ($version.stdout | str trim), rustc: (^rustc -Vv), harnesses: (harnesses)}
    $metadata | to json --indent 2 | save ($out | path join 'provenance.json')
    cd $ROOT
    $env.CARGO_NET_OFFLINE = 'true'
    $env.CARGO_TERM_COLOR = 'never'
    mut failed = []
    for h in (harnesses) {
        print $'Proving ($h.crate)::($h.name)'
        # A hung solver is a recorded failure, not a missing or successful verdict.
        let flags = ($h.cargo_flags? | default [])
        # The three-rectangle proof succeeded in 582s on the same toolchain;
        # 600s leaves too little headroom for solver and runner variation.
        let budget = ($h.timeout? | default '600s')
        let result = (do { ^timeout $budget cargo kani -p $h.crate --harness $h.name ...$flags } | complete)
        $result.stdout | ansi strip | save ($out | path join $'($h.name).stdout.log')
        $result.stderr | ansi strip | save ($out | path join $'($h.name).stderr.log')
        {crate: $h.crate, harness: $h.name, exit_code: $result.exit_code, success: ($result.exit_code == 0 and ($result.stdout | str contains 'VERIFICATION:- SUCCESSFUL'))} | to json --indent 2 | save ($out | path join $'($h.name).json')
        print --no-newline $result.stdout
        print --stderr --no-newline $result.stderr
        if $result.exit_code != 0 or not ($result.stdout | str contains 'VERIFICATION:- SUCCESSFUL') {
            $failed = ($failed | append $h.name)
        }
    }
    if not ($failed | is-empty) { error make {msg: $'KANI FAILURE: ($failed | str join ", ")'} }
}

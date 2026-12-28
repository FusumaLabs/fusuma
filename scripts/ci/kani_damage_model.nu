#!/usr/bin/env nu
# Explicit opt-in experiment. It does not replace the ordinary Kani gate.
use kani_tsubo.nu [guard require-verdict]
const ROOT = (path self | path dirname | path join '..' '..' | path expand --strict)

export def models [] {
    [damage_bounded_real_waste damage_three_nondeterministic_waste]
}

export def model-flags [name: string] {
    if $name == 'damage_three_nondeterministic_waste' { ['-Z' 'stubbing'] } else { [] }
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
    {source: $head, kani: ($version.stdout | str trim), rustc: (^rustc -Vv), harnesses: (models), scope: 'experimental bounded waste overapproximation pilot'} | to json --indent 2 | save ($out | path join provenance.json)
    cd $ROOT
    $env.CARGO_NET_OFFLINE = 'true'
    $env.CARGO_TERM_COLOR = 'never'
    mut failed = []
    for name in (models) {
        print $'Proving fusuma-ui::($name)'
        let started = (date now)
        let flags = (model-flags $name)
        let result = (do { ^timeout 600s cargo kani -p fusuma-ui --harness $name --no-default-features ...$flags } | complete)
        let elapsed_ms = (((date now) - $started) / 1ms | into int)
        $result.stdout | ansi strip | save ($out | path join $'($name).stdout.log')
        $result.stderr | ansi strip | save ($out | path join $'($name).stderr.log')
        let success = (try { require-verdict $result; true } catch { false })
        {harness: $name, elapsed_ms: $elapsed_ms, exit_code: $result.exit_code, success: $success} | to json --indent 2 | save ($out | path join $'($name).json')
        print --no-newline $result.stdout
        print --stderr --no-newline $result.stderr
        if not $success { $failed = ($failed | append $name) }
    }
    if not ($failed | is-empty) { error make {msg: $'KANI PILOT FAILURE: ($failed | str join ", ")'} }
    print 'Both bounded experimental harnesses verified; this alone does not establish the original proof. This is not the ordinary Kani gate or release qualification.'
}

#!/usr/bin/env nu
# Real PID-namespace teardown test with an 8 MiB Docker tmpfs; no Cargo or host disk filling.
use q8_capture.nu [supervise execute]

def main [] {
    if $nu.pid != 1 { error make {msg: 'teardown probe requires isolated container PID 1'} }
    let evidence = '/q8-evidence'
    let guard = ($evidence | path join guard.log)
    let child = '/repo/scripts/ci/q8_teardown_child.nu'
    let process_env = {PATH: '/opt/cargo/bin:/usr/bin:/bin', HOME: $evidence, TMPDIR: $evidence}
    # Before the host has observed docker top, return above the floor; after its trigger use df on
    # the real isolated 8 MiB tmpfs. The parent verifies the measured value, not just an error.
    let result = (supervise {
        execute ['nu' '--no-config-file' $child $evidence] $evidence $process_env
    } {
        if (($evidence | path join trigger.txt) | path exists) {
            let df = (do { ^df --output=avail -B1 -- /q8-low } | complete)
            if $df.exit_code != 0 { error make {msg: 'tmpfs df failed'} }
            $df.stdout | lines | last | str trim | into int
        } else { 18253611008 }
    } 17179869184 $guard 100ms)
    error make {msg: $"unexpected child completion without low-disk guard: ($result.exit_code)"}
}

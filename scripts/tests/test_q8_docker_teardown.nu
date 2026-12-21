#!/usr/bin/env nu
# Fake policy controls only; no Docker, Cargo, GPU, actual low-disk or renderer.
use std/assert
use ../ci/q8_docker_teardown.nu [classify host-child-pid require-space]

def rejects [f: closure] { assert (try { do $f; false } catch { true }) }

def main [] {
    let good = {exit: 1, running: false, oom: false, error: '', low: 1048576,
        top: 'nu /repo/scripts/ci/q8_teardown_child.nu',
        stderr: 'disk floor crossed or df failed during command', escaped: false, child_gone: true}
    assert (classify $good)
    assert equal (require-space {exit_code: 0, stdout: "Avail\n21474836480\n"}) 21474836480
    rejects { require-space {exit_code: 0, stdout: "Avail\n21474836479\n"} | ignore }
    rejects { require-space {exit_code: 0, stdout: "Avail\ninvalid\n"} | ignore }
    rejects { require-space {exit_code: 1, stdout: "Avail\n99999999999\n"} | ignore }
    let top = "PID PPID COMMAND\n  1234  1000 nu /repo/scripts/ci/q8_teardown_child.nu\n"
    assert equal (host-child-pid $top) 1234
    rejects { host-child-pid 'PID PPID COMMAND' | ignore }
    rejects { host-child-pid $"($top)($top)" | ignore }
    rejects { host-child-pid 'garbage 1 q8_teardown_child.nu' | ignore }
    for bad in [
        ($good | upsert exit 0)
        ($good | upsert running true)
        ($good | upsert oom true)
        ($good | upsert error 'container failure')
        ($good | upsert low 0)
        ($good | upsert low 8388609)
        ($good | upsert top 'no child')
        ($good | upsert stderr 'other failure')
        ($good | upsert escaped true)
        ($good | upsert child_gone false)
    ] { assert (not (classify $bad)) }
    let probe = ($env.CURRENT_FILE | path dirname | path join ../ci/q8_teardown_probe.nu | path expand)
    let refusal = (do { ^nu --no-config-file $probe } | complete)
    assert ($refusal.exit_code != 0)
    assert ($refusal.stderr | str contains 'teardown probe requires isolated container PID 1')
    print 'Q8 Docker teardown classifier: fake controls and PID-1 refusal passed (no Docker run)'
}

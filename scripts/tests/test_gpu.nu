#!/usr/bin/env nu
# ── Fusuma · test_gpu.nu ──────────────────────────────────────────────────

use std/assert
use runner.nu *
use ../ci/gpu.nu [commands]

def "test gpu: the engine tests run one at a time, then the gallery" [] {
    let c = commands
    assert equal ($c | length) 2
    assert ($c.0 | any {|w| $w == "--test-threads" })
    assert equal ($c.0 | where $it == "gpu" | length) 2
    assert ($c.1 | any {|w| $w == "--ignored" })
    assert ($c | all {|l| ($l | first 2) == [cargo test] and ("--release" in $l) })
}

def main [] { run-tests }

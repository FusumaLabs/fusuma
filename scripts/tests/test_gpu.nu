#!/usr/bin/env nu
# ── Fusuma · test_gpu.nu ──────────────────────────────────────────────────

use std/assert
use runner.nu *
use ../ci/gpu.nu [commands]

def "test gpu: the engine tests run one at a time, then the gallery" [] {
    let c = commands
    assert equal ($c | length) 4
    assert ($c.0 | any {|w| $w == "--test-threads" })
    assert equal ($c.0 | where $it == "gpu" | length) 2
    assert equal $c.1 [cargo test --release -p sumie --features gpu --test asymmetric_shadow_gpu -- --test-threads "1"]
    assert equal $c.2 [cargo test --release -p sumie --no-default-features --features bitmap-color,gpu-profile --test bitmap_color -- --test-threads "1"]
    assert ($c.3 | any {|w| $w == "--ignored" })
    assert ($c | all {|l| ($l | first 2) == [cargo test] and ("--release" in $l) })
}

def main [] { run-tests }

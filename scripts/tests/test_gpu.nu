#!/usr/bin/env nu
# ── Fusuma · test_gpu.nu ──────────────────────────────────────────────────

use std/assert
use runner.nu *
use ../ci/gpu.nu [commands]

def "test gpu: the engine tests run one at a time, then the gallery" [] {
    let c = commands
    assert equal ($c | length) 10
    assert ($c.0 | any {|w| $w == "--test-threads" })
    assert equal ($c.0 | where $it == "gpu" | length) 2
    assert equal $c.1 [cargo test --release -p sumie --features gpu --test asymmetric_shadow_gpu -- --test-threads "1"]
    assert equal $c.2 [cargo test --release -p sumie --no-default-features --features bitmap-color,gpu-profile --test bitmap_color -- --test-threads "1"]
    assert ($c.3 | any {|w| $w == "--ignored" })
    assert equal $c.4 [cargo test --release -p fusuma-platform-desktop --features gpu --test surfaces -- --test-threads "1"]
    assert equal $c.5 [cargo test --release -p vello-oracle --features gpu --lib gpu::present_tests::regression_checked_present_distinguishes_record_failure_and_submission -- --exact --test-threads "1"]
    assert equal $c.6 [cargo test --release -p vello-oracle --features gpu --test gpu_pages -- --test-threads "1"]
    assert equal $c.7 [cargo test --release -p vello-oracle --test gallery_pages sumie_draws_every_page_as_vello -- --ignored --exact --nocapture]
    let trial_features = "gpu-profile,gpu-admission-trial,gpu-compact-path-trial,gpu-shadow-cache-trial"
    assert equal $c.8 [cargo test --release --locked -p sumie --features $trial_features --test gpu -- --test-threads "1"]
    assert equal $c.9 [cargo test --release --locked -p sumie --features $trial_features --lib]
    assert ($c | all {|l| ($l | first 2) == [cargo test] and ("--release" in $l) })
}

def main [] { run-tests }

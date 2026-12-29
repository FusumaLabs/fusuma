#!/usr/bin/env nu
# ──────────────────────────────────────────────────────────────────────────────
# Fusuma — sumie's GPU engine on a GPU made of software (lavapipe)
# ──────────────────────────────────────────────────────────────────────────────
# The GPU engine's tests (the shared conformance suite and every scene against
# the CPU engine, bit-exact) and every gallery page against the CPU engine, on
# the adapter the machine has: in CI, Mesa's lavapipe (`mesa-vulkan-drivers`).
# A machine without an adapter fails here instead of skipping.
#
# Usage: nu scripts/ci/gpu.nu
# ──────────────────────────────────────────────────────────────────────────────

# The cargo command lines this runs.
export def commands []: nothing -> list<list<string>> {
    [
        [cargo test --release -p sumie --features gpu --test gpu -- --test-threads "1"]
        [cargo test --release -p sumie --features gpu --test asymmetric_shadow_gpu -- --test-threads "1"]
        [cargo test --release -p sumie --no-default-features --features bitmap-color,gpu-profile --test bitmap_color -- --test-threads "1"]
        [cargo test --release -p fusuma-platform-desktop --features gpu --test gpu_pages -- --ignored --nocapture]
        [cargo test --release -p fusuma-platform-desktop --features gpu --test surfaces -- --test-threads "1"]
        [cargo test --release -p vello-oracle --features gpu --lib gpu::present_tests::regression_checked_present_distinguishes_record_failure_and_submission -- --exact --test-threads "1"]
        [cargo test --release -p vello-oracle --features gpu --test gpu_pages -- --test-threads "1"]
        [cargo test --release -p vello-oracle --test gallery_pages sumie_draws_every_page_as_vello -- --ignored --exact --nocapture]
        [cargo test --release --locked -p sumie --features "gpu-profile,gpu-admission-trial,gpu-compact-path-trial,gpu-shadow-cache-trial" --test gpu -- --test-threads "1"]
        [cargo test --release --locked -p sumie --features "gpu-profile,gpu-admission-trial,gpu-compact-path-trial,gpu-shadow-cache-trial" --lib]
    ]
}

def main [] {
    $env.SUMIE_GPU_REQUIRED = "1"
    for c in (commands) { run-external $c.0 ...($c | skip 1) }
}

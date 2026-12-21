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
    ]
}

def main [] {
    $env.SUMIE_GPU_REQUIRED = "1"
    for c in (commands) { run-external $c.0 ...($c | skip 1) }
}

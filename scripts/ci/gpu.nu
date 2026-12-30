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

# Trial features share one GPU run; explicitly include the separate compact target.
export def trial-command []: nothing -> list<string> {
    [cargo test --release --locked -p sumie --features "gpu-profile,gpu-admission-trial,gpu-compact-path-trial,gpu-shadow-cache-trial" --test gpu --test compact_mixed_runs -- --test-threads "1"]
}

# A successful Cargo exit alone can mean zero selected tests after a cfg or rename.
export def require-trial-result [result: record] {
    if $result.exit_code != 0 { error make {msg: 'GPU trial command failed'} }
    let lines = ($result.stdout | ansi strip | lines)
    for name in [regression_planned_filter_bounds_match_full_gpu_pixels mixed_path_and_full_quads_count_ordered_runs_and_actual_uploads] {
        let expected = $'test ($name) ... ok'
        if (($lines | where {|line| $line == $expected } | length) != 1) {
            error make {msg: $'GPU trial gate requires exactly one successful ($name)'}
        }
    }
}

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
        (trial-command)
        [cargo test --release --locked -p sumie --features "gpu-profile,gpu-admission-trial,gpu-compact-path-trial,gpu-shadow-cache-trial" --lib]
    ]
}

def main [] {
    $env.SUMIE_GPU_REQUIRED = "1"
    for c in (commands) {
        if $c == (trial-command) {
            let result = (do { run-external $c.0 ...($c | skip 1) } | complete)
            print --no-newline $result.stdout
            print --stderr --no-newline $result.stderr
            require-trial-result $result
        } else {
            run-external $c.0 ...($c | skip 1)
        }
    }
}

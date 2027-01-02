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
    [cargo test --release --locked -p sumie --features "gpu-profile,gpu-admission-trial,gpu-compact-path-trial,gpu-shadow-cache-trial" --test gpu --test compact_mixed_runs --test text_shader_gpu_paint --test text_shader_prepared_demo --test shadow_cache_scan_gpu --test resident_shadow_prototype -- --test-threads "1"]
}

export def text-shader-command []: nothing -> list<string> {
    [cargo test --release --locked -p vello-oracle --features gpu --test text_shader_gpu --test text_shader_sine_oracle --test text_shader_runtime_adapter --test text_shader_division_adapter --test text_shader_resident_bench --test compute_triangle_coverage --test clipped_effect_gpu -- --test-threads "1"]
}

# A successful Cargo exit alone can mean zero selected tests after a cfg or rename.
def require-named-results [result: record, names: list<string>] {
    if $result.exit_code != 0 { error make {msg: 'GPU test command failed'} }
    let lines = ($result.stdout | ansi strip | lines)
    for name in $names {
        let expected = $'test ($name) ... ok'
        if (($lines | where {|line| $line == $expected } | length) != 1) {
            error make {msg: $'GPU gate requires exactly one successful ($name)'}
        }
    }
}

export def require-trial-result [result: record] {
    require-named-results $result [prepared_paint_compiles_once_and_paints_every_frame_without_a_readback a_frame_the_domain_does_not_cover_falls_back_and_never_recompiles_itself the_route_is_the_proof_and_not_a_size_threshold a_paint_belongs_to_the_renderer_that_compiled_it_and_falls_back_on_any_other prepared_and_fallback_frames_are_the_cpu_picture resident_r8_alpha_mask_colours_one_upload_and_matches_cpu_and_rgba_sprites draw_time_opacity_from_a_full_opacity_mask_is_within_one_level translated_resident_mask_matches_shadow_and_avoids_repeated_uploads mixed_shadow_scans_match_trial_disabled_pixels checked_text_shader_paints_ordered_clipped_pixels_and_falls_back regression_planned_filter_bounds_match_full_gpu_pixels mixed_path_and_full_quads_count_ordered_runs_and_actual_uploads regression_streaming_path_keys_insert_and_retain_fresh_gpu_pixels regression_clipped_shifted_shadow_matches_padded_cpu_and_integer_oracle]
}

export def require-text-shader-result [result: record] {
    require-named-results $result [sine_is_opt_in_so_no_existing_program_gains_a_route sine_sweep_of_every_residue_matches_the_cpu_exactly sine_at_the_i32_extremes_matches_the_cpu_and_out_of_domain_frames_decline compute_triangle_coverage_matches_sumie_cpu_for_dynamic_clipped_cases matched_resident_shader_routes_and_domain_fallback division_ramp_runs_on_gpu_and_out_of_domain_frames_fall_back checked_text_shader_compute_matches_cpu_integer_channels text_shader_fixtures_are_domain_checked_and_have_expected_cpu_edges checked_adapter_dispatches_clipped_local_coordinates_and_declines_bad_frames clipped_opacity_sumie_gpu_and_vello_hybrid_match_integer_scene hybrid_declines_drop_shadow_instead_of_claiming_effect_support]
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
        (text-shader-command)
    ]
}

def main [] {
    $env.SUMIE_GPU_REQUIRED = "1"
    for c in (commands) {
        if $c == (trial-command) or $c == (text-shader-command) {
            let result = (do { run-external $c.0 ...($c | skip 1) } | complete)
            print --no-newline $result.stdout
            print --stderr --no-newline $result.stderr
            if $c == (trial-command) { require-trial-result $result } else { require-text-shader-result $result }
        } else {
            run-external $c.0 ...($c | skip 1)
        }
    }
}

#!/usr/bin/env nu
# ── Fusuma · test_gpu.nu ──────────────────────────────────────────────────

use std/assert
use runner.nu *
use ../ci/gpu.nu [commands require-trial-result require-text-shader-result]
const ROOT = (path self | path dirname | path join '..' '..')

def "test gpu: the engine tests run one at a time, then the gallery" [] {
    let c = commands
    assert equal ($c | length) 11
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
    assert equal $c.8 [cargo test --release --locked -p sumie --features $trial_features --test gpu --test compact_mixed_runs --test text_shader_gpu_paint --test text_shader_prepared_demo --test shadow_cache_scan_gpu --test resident_shadow_prototype -- --test-threads "1"]
    assert equal $c.9 [cargo test --release --locked -p sumie --features $trial_features --lib]
    assert equal $c.10 [cargo test --release --locked -p vello-oracle --features gpu --test text_shader_gpu --test text_shader_sine_oracle --test text_shader_runtime_adapter --test text_shader_division_adapter --test text_shader_resident_bench --test compute_triangle_coverage --test clipped_effect_gpu -- --test-threads "1"]
    assert ($c | all {|l| ($l | first 2) == [cargo test] and ("--release" in $l) })
}

def "test gpu: github and gitea use the shared gate" [] {
    for workflow in [.github .gitea] {
        let ci = (open ($ROOT | path join $workflow workflows ci.yml))
        let calls = ($ci.jobs.gpu.steps | where {|step| ($step | get -o run) == 'nu scripts/ci/gpu.nu' })
        assert equal ($calls | length) 1
    }
}

def "test gpu: trial gate requires all exact successful named tests" [] {
    let good = {exit_code: 0, stdout: "test prepared_paint_compiles_once_and_paints_every_frame_without_a_readback ... ok\ntest a_frame_the_domain_does_not_cover_falls_back_and_never_recompiles_itself ... ok\ntest the_route_is_the_proof_and_not_a_size_threshold ... ok\ntest a_paint_belongs_to_the_renderer_that_compiled_it_and_falls_back_on_any_other ... ok\ntest prepared_and_fallback_frames_are_the_cpu_picture ... ok\ntest resident_r8_alpha_mask_colours_one_upload_and_matches_cpu_and_rgba_sprites ... ok\ntest draw_time_opacity_from_a_full_opacity_mask_is_within_one_level ... ok\ntest translated_resident_mask_matches_shadow_and_avoids_repeated_uploads ... ok\ntest mixed_shadow_scans_match_trial_disabled_pixels ... ok\ntest checked_text_shader_paints_ordered_clipped_pixels_and_falls_back ... ok\nrunning 1 test\ntest regression_planned_filter_bounds_match_full_gpu_pixels ... ok\nrunning 1 test\ntest mixed_path_and_full_quads_count_ordered_runs_and_actual_uploads ... ok\ntest regression_streaming_path_keys_insert_and_retain_fresh_gpu_pixels ... ok\ntest regression_clipped_shifted_shadow_matches_padded_cpu_and_integer_oracle ... ok\n"}
    require-trial-result $good
    assert error {|| require-trial-result ($good | upsert exit_code 1) }
    assert error {|| require-trial-result ($good | update stdout { str replace 'test regression_planned_filter_bounds_match_full_gpu_pixels ... ok' 'running 0 tests' }) }
    assert error {|| require-trial-result ($good | update stdout { str replace 'test mixed_path_and_full_quads_count_ordered_runs_and_actual_uploads ... ok' 'running 0 tests' }) }
    assert error {|| require-trial-result ($good | update stdout { str replace 'test regression_streaming_path_keys_insert_and_retain_fresh_gpu_pixels ... ok' 'running 0 tests' }) }
    assert error {|| require-trial-result ($good | update stdout { str replace 'test regression_clipped_shifted_shadow_matches_padded_cpu_and_integer_oracle ... ok' 'running 0 tests' }) }
    assert error {|| require-trial-result ($good | update stdout { $in + "test regression_clipped_shifted_shadow_matches_padded_cpu_and_integer_oracle ... ok\n" }) }
    assert error {|| require-trial-result ($good | update stdout { str replace '... ok' '... ignored' }) }
    assert error {|| require-trial-result ($good | update stdout { $in + "test regression_planned_filter_bounds_match_full_gpu_pixels ... ok\n" }) }
    assert error {|| require-trial-result ($good | update stdout { str replace 'test regression_planned_filter_bounds_match_full_gpu_pixels ... ok' 'test unrelated_regression_planned_filter_bounds_match_full_gpu_pixels ... ok' }) }
}

def "test gpu: text shader gate requires CPU control and actual GPU test" [] {
    let gpu = 'test checked_text_shader_compute_matches_cpu_integer_channels ... ok'
    let cpu = 'test text_shader_fixtures_are_domain_checked_and_have_expected_cpu_edges ... ok'
    let adapter = 'test checked_adapter_dispatches_clipped_local_coordinates_and_declines_bad_frames ... ok'
    let opacity = 'test clipped_opacity_sumie_gpu_and_vello_hybrid_match_integer_scene ... ok'
    let capability = 'test hybrid_declines_drop_shadow_instead_of_claiming_effect_support ... ok'
    let division = 'test division_ramp_runs_on_gpu_and_out_of_domain_frames_fall_back ... ok'
    let sine = ['test sine_is_opt_in_so_no_existing_program_gains_a_route ... ok' 'test sine_sweep_of_every_residue_matches_the_cpu_exactly ... ok' 'test sine_at_the_i32_extremes_matches_the_cpu_and_out_of_domain_frames_decline ... ok'] | str join "\n"
    let triangle = 'test compute_triangle_coverage_matches_sumie_cpu_for_dynamic_clipped_cases ... ok'
    let resident = 'test matched_resident_shader_routes_and_domain_fallback ... ok'
    let good = {exit_code: 0, stdout: (([$gpu $cpu $adapter $opacity $capability $division $resident $triangle $sine] | str join "\n") + "\n")}
    assert error {|| require-text-shader-result ($good | upsert stdout ([$gpu $cpu $adapter $capability] | str join "\n")) }
    require-text-shader-result $good
    for stdout in [$gpu $cpu ($gpu + "\n" + $cpu) ($good.stdout + $gpu) 'running 0 tests'] {
        assert error {|| require-text-shader-result ($good | upsert stdout $stdout) }
    }
    assert error {|| require-text-shader-result ($good | upsert exit_code 1) }
}

def main [] { run-tests }

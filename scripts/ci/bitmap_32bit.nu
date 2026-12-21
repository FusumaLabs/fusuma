#!/usr/bin/env nu
# Executable 32-bit bitmap guard and CPU parity gate. The target, multilib linker,
# runtime and Cargo dependencies must already be provisioned; this script never
# installs or downloads them. A cross-check or a zero-test run is not evidence.
# Usage: nu scripts/ci/bitmap_32bit.nu

const TARGET = "i686-unknown-linux-gnu"
const PREFIX = "cpu::text::bitmap::tests::"

# One exact test per invocation makes a renamed, filtered or skipped test fail closed.
export def commands []: nothing -> list<record> {
    let base = [cargo test --locked --offline --color never --target $TARGET -p sumie --no-default-features --features bitmap-color]
    [
        {suite: lib, name: $"($PREFIX)regression_32_bit_strike_extent_guard_on_fixture_fonts", ignored: true}
        {suite: lib, name: $"($PREFIX)regression_fixture_strike_png_dimensions_alpha_and_channels_are_exact", ignored: false}
        {suite: lib, name: $"($PREFIX)regression_original_two_by_two_strikes_keep_bilinear_alpha_and_color", ignored: false}
        {suite: bitmap_color, name: regression_original_two_by_two_strikes_blend_expected_sampled_colors, ignored: false}
        {suite: bitmap_color, name: regression_color_bitmap_partial_repaint_matches_full_and_ignores_text_color, ignored: false}
        {suite: bitmap_color, name: regression_transformed_bitmap_text_keeps_its_fallback_font_and_colors, ignored: false}
        {suite: bitmap_color, name: regression_bitmap_glyphs_draw_on_rgb565, ignored: false}
    ] | each {|test|
        let selector = if $test.suite == "lib" { [--lib] } else { [--test bitmap_color] }
        let ignored = if $test.ignored { [--ignored] } else { [] }
        $test | upsert command [...$base ...$selector -- --exact $test.name ...$ignored]
    }
}

export def passed [output: string, name: string]: nothing -> bool {
    let lines = $output | lines | each {|line| $line | str trim }
    let running = ($lines | where $it == "running 1 test" | length)
    let named = ($lines | where $it == $"test ($name) ... ok" | length)
    let result = ($lines | where {|line| $line =~ '^test result: ok\. 1 passed; 0 failed; 0 ignored; ' } | length)
    $running == 1 and $named == 1 and $result == 1
}

def main [] {
    $env.CARGO_NET_OFFLINE = "true"
    $env.CARGO_BUILD_JOBS = "2"
    # Applies to dependencies as well as the test crate, even if a caller has set
    # RUSTFLAGS or a Cargo profile override. Target-specific linker config remains usable.
    $env.CARGO_ENCODED_RUSTFLAGS = "-Coverflow-checks=yes"
    for test in (commands) {
        print $"▶ 32-bit ($test.name)"
        let cmd = $test.command
        let result = (do { run-external $cmd.0 ...($cmd | skip 1) } | complete)
        if ($result.stdout | is-not-empty) { print $result.stdout }
        if ($result.stderr | is-not-empty) { print --stderr $result.stderr }
        if $result.exit_code != 0 or not (passed $result.stdout $test.name) {
            print --stderr $"FAILED: ($test.name) did not execute exactly once and pass"
            exit 1
        }
    }
    print "32-bit bitmap CPU gate passed; no GPU or real-font parity is implied."
}

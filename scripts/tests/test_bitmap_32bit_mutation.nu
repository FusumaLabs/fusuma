#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/bitmap_32bit_mutation.nu [free_kib mutate mutant_failed]

const GUARD = "if extent.is_none_or(|bytes| bytes > usize::MAX as u64) {"
const TEST = "cpu::text::bitmap::tests::regression_32_bit_strike_extent_guard_on_fixture_fonts"

def "test bitmap mutation: disk probe refuses malformed output" [] {
    let sample = "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/test 30000000 100 20000000 1% /scratch\n"
    assert equal (free_kib $sample) 20000000
    assert error { free_kib "missing" }
    assert error { free_kib $"($sample)($sample)" }
}

def "test bitmap mutation: only one targeted format bypasses the unique guard" [] {
    for format in [Sbix Cbdt] {
        let source = $"before\n($GUARD)\ncontinue;\n}\nafter"
        let expected = $"before\nif format != BitmapFormat::($format) " + "&& extent.is_none_or(|bytes| bytes > usize::MAX as u64) {\ncontinue;\n}\nafter"
        assert equal (mutate $source $format) $expected
    }
    assert error { mutate "no guard" Sbix }
    assert error { mutate $"($GUARD)($GUARD)" Sbix }
    assert error { mutate $GUARD Unsupported }
}

def "test bitmap mutation: failure must name test and matching dependency overflow" [] {
    for format in [Sbix Cbdt] {
        let file = if $format == "Sbix" { "generated_sbix.rs" } else { "generated_cblc.rs" }
        let output = $"test ($TEST) ... FAILED\nthread panicked at /cache/read-fonts-0.46.0/generated/($file):110:13:\nattempt to add with overflow"
        let good = {stdout: $output, stderr: "", exit_code: 101}
        assert (mutant_failed $good $format)
        assert not (mutant_failed ($good | upsert exit_code 0) $format)
        assert not (mutant_failed ($good | upsert stdout ($output | str replace "FAILED" "ok")) $format)
        assert not (mutant_failed ($good | upsert stdout ($output | str replace "attempt to add with overflow" "other error")) $format)
        assert not (mutant_failed ($good | upsert stdout ($output | str replace $file "wrong.rs")) $format)
        assert not (mutant_failed ($good | upsert stdout ($output | str replace "read-fonts-0.46.0" "read-fonts-0.47.0")) $format)
    }
    assert not (mutant_failed {stdout: "", stderr: "", exit_code: 1} Other)
}

def main [] { run-tests }

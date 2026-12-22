#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/text_profile_gate.nu [commands]
use ../ci/bitmap_32bit.nu [passed]

def 'test Q20 matrix: all feature surfaces are isolated and named' [] {
    let matrix = commands
    assert equal ($matrix | length) 6
    assert equal ($matrix | where features == text | length) 1
    assert equal ($matrix | where features == bitmap-color | length) 1
    assert equal ($matrix | where features == text-profile | length) 2
    assert equal ($matrix | where features == 'text-profile,bitmap-color' | length) 2
    assert ($matrix | all {|t| '--locked' in $t.command and '--no-default-features' in $t.command and '--exact' in $t.command and $t.name in $t.command })
    assert ($matrix | all {|t| '--ignored' not-in $t.command and '--include-ignored' not-in $t.command })
    assert equal ($matrix | where name =~ 'transient_bitmaps' | length) 1
}

def 'test Q20 matrix: zero ignored wrong and duplicate test results fail' [] {
    let name = 'cpu::text::tests::profile_counts_transient_bitmaps_and_bitmap_evictions'
    let receipt = $"running 1 test\ntest ($name) ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 8 filtered out; finished in 0.00s\n"
    assert (passed $receipt $name)
    assert not (passed ($receipt | str replace 'running 1 test' 'running 0 tests') $name)
    assert not (passed ($receipt | str replace $'test ($name) ... ok' 'test wrong ... ok') $name)
    assert not (passed ($receipt | str replace '1 passed; 0 failed' '0 passed; 0 failed') $name)
    assert not (passed ($receipt | str replace '0 ignored' '1 ignored') $name)
    assert not (passed $'($receipt)($receipt)' $name)
}

def main [] { run-tests }

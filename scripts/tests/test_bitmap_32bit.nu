#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/bitmap_32bit.nu [commands passed]

def "test bitmap32: commands execute targeted offline bitmap tests" [] {
    let c = commands
    assert equal ($c | length) 7
    assert equal ($c | where ignored == true | length) 1
    assert ($c | all {|t| "--offline" in $t.command and "--locked" in $t.command })
    assert ($c | all {|t| "i686-unknown-linux-gnu" in $t.command and "bitmap-color" in $t.command })
    assert ($c | all {|t| "--exact" in $t.command })
    assert equal ($c | where suite == lib | length) 3
    assert equal ($c | where suite == bitmap_color | length) 4
    assert equal ($c | get name | uniq | length) 7
}

def "test bitmap32: receipt requires the named test exactly once" [] {
    let name = "cpu::text::bitmap::tests::example"
    let receipt = $"running 1 test\ntest ($name) ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 8 filtered out; finished in 0.00s\n"
    assert (passed $receipt $name)
    assert not (passed ($receipt | str replace "running 1 test" "running 0 tests") $name)
    assert not (passed ($receipt | str replace $"test ($name) ... ok" "test wrong ... ok") $name)
    assert not (passed ($receipt | str replace "1 passed; 0 failed" "0 passed; 0 failed") $name)
    assert not (passed ($receipt | str replace "0 ignored" "1 ignored") $name)
    assert not (passed $"($receipt)($receipt)" $name)
}

def main [] { run-tests }

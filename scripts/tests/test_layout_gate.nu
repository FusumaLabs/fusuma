#!/usr/bin/env nu
# ── Fusuma · test_layout_gate.nu ──────────────────────────────────────────

use std/assert
use runner.nu *
use ../ci/layout_gate.nu [steps problem]

def "test layout gate: a clean step has no problem" [] {
    assert equal (problem { exit_code: 0, stderr: "   Compiling x\n    Finished" }) null
}

def "test layout gate: a warning is a problem even when cargo succeeds" [] {
    let p = problem { exit_code: 0, stderr: "warning: unused variable `x`\n  --> a.rs" }
    assert equal $p ["warning: unused variable `x`"]
}

def "test layout gate: a failing step names what failed" [] {
    let p = problem { exit_code: 101, stderr: "test a::b ... FAILED\nerror: test failed" }
    assert equal ($p | length) 2
}

def "test layout gate: the debug profile is tested" [] {
    let debug = steps | where { |s| $s.name =~ 'debug' }
    assert equal ($debug | length) 2
    assert ($debug | all { |s| not ($s.args | any { |a| $a == "--release" }) })
    assert ($debug | any { |s| $s.args | any { |a| $a == "fusuma-ui" } })
}

def "test layout gate: the toolkit is tested as a chip builds it, where a node has its smaller budget" [] {
    let chip = steps | where { |s| ($s.args | first) == "test" and ($s.args | any { |a| $a == "--no-default-features" }) }
    assert equal ($chip | length) 1
    assert ($chip.0.args | any { |a| $a == "fusuma-ui" })
}

def "test layout gate: work that takes time is linted, built for the web and tested in both profiles" [] {
    let wanted = steps | where { |s| $s.args | any { |a| $a == "async" } }
    assert equal ($wanted | each { |s| $s.args | first } | sort) [check clippy test test]
    let tests = $wanted | where { |s| ($s.args | first) == "test" }
    # A debug build stops at work that found no place; a release build counts it: each has its own test.
    assert equal ($tests | where { |s| $s.args | any { |a| $a == "--release" } } | length) 1
    assert ($wanted | any { |s| $s.args | any { |a| $a == "wasm32-unknown-unknown" } })
}

def main [] { run-tests }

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
    assert equal ($debug | length) 1
    assert (not ($debug.0.args | any { |a| $a == "--release" }))
}

def main [] { run-tests }

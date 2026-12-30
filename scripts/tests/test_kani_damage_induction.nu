#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/kani_damage_induction.nu [cases require-selection require-control]
use ../ci/kani_tsubo.nu [harnesses]
const ROOT = (path self | path dirname | path join '..' '..')

def 'test induction: exact distinct harnesses and additive gate' [] {
    assert equal (cases | get name) [damage_induction_base damage_induction_transition damage_reach_base damage_reach_one damage_reach_two]
    assert equal (cases | get seconds) [600 900 120 120 120]
    let workflow = (open ($ROOT | path join .github workflows kani-tsubo.yml))
    assert equal $workflow.on.workflow_dispatch.inputs.damage_induction.default false
    assert equal ($workflow.jobs.kani-engines | get -o if) null
    assert equal ($workflow.jobs.damage-induction | get if) "github.event_name == 'workflow_dispatch' && inputs.damage_induction == true"
    assert ('damage_three_rectangles_coverage_and_bounds' in (harnesses | get name))
}

def 'test induction: select only exact harness' [] {
    let line = 'Checking harness pieces::kani_damage_induction::damage_induction_base...'
    require-selection {stdout: $line} damage_induction_base
    assert error {|| require-selection {stdout: $line} damage_induction_transition }
    assert error {|| require-selection {stdout: $'($line)\n($line)'} damage_induction_base }
    assert error {|| require-selection {stdout: ''} damage_induction_base }
}

def 'test induction: expected failure requires sole named assertion' [] {
    let good = "\nCheck 1: sample.panic\n - Description: \"damage induction base reachable\"\n - Status: FAILURE\nVERIFICATION:- FAILED"
    require-control {exit_code: 1, stdout: $good} 'damage induction base reachable'
    assert error {|| require-control {exit_code: 124, stdout: $good} 'damage induction base reachable' }
    assert error {|| require-control {exit_code: 1, stdout: 'compiler error'} 'damage induction base reachable' }
    assert error {|| require-control {exit_code: 1, stdout: $good} 'damage induction transition reachable' }
    assert error {|| require-control {exit_code: 1, stdout: $'($good)\nCheck 2: bad\n - Description: "other"\n - Status: FAILURE'} 'damage induction base reachable' }
}

def 'test induction: original domain and production operation retained' [] {
    let source = (open --raw ($ROOT | path join crates fusuma-ui src kani_damage_induction.rs))
    assert ($source | str contains 'kani::assume(x <= 15 && y <= 15)')
    assert ($source | str contains '(1..=4).contains(&w) && (1..=4).contains(&h)')
    assert ($source | str contains 'kani::assume(pieces.covers(&witness))')
    assert ($source | str contains 'assert!(pieces.covers(&witness))')
    assert ($source | str contains 'assert!(pieces.covers(&added))')
    assert ($source | str contains 'check_transition(if kani::any() { 1 } else { 2 })')
    assert ($source | str contains 'check_transition(1)')
    assert ($source | str contains 'check_transition(2)')
    assert equal ($source | split row 'pieces.add(added);' | length) 3
    assert (not ($source | str contains '#[kani::stub'))
    assert equal ($source | split row '#[kani::unwind(6)]' | length) 6
}

def main [] { run-tests }

#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/kani_extended_batch.nu [proofs controls require-selection require-control]
use ../ci/kani_tsubo.nu [harnesses]

const ROOT = (path self | path dirname | path join '..' '..')

def 'test batch: separate registered proofs and controls' [] {
    assert equal (proofs | length) 6
    assert equal (proofs | uniq | length) 6
    assert equal (controls | length) 2
    for name in (proofs) { assert equal (harnesses | where name == $name | length) 1 }
    for c in (controls) { assert equal (harnesses | where name == $c.name | length) 0 }
    let workflow = (open ($ROOT | path join .github workflows kani-tsubo.yml))
    assert equal ($workflow.jobs.kani-engines | get -o if) null
    assert equal $workflow.on.workflow_dispatch.inputs.extended_batch.default false
    assert equal ($workflow.jobs.extended-batch | get if) "github.event_name == 'workflow_dispatch' && inputs.extended_batch == true"
}

def 'test batch: exact single harness selection' [] {
    let name = 'tsubo_extended_batch_extents_zero_nonvacuity'
    let line = $'Checking harness extended_grid::kani_extended_grid::($name)...'
    require-selection {stdout: $line} $name
    assert error {|| require-selection {stdout: ''} $name }
    assert error {|| require-selection {stdout: $'($line)(char nl)($line)'} $name }
    assert error {|| require-selection {stdout: ($line | str replace 'zero' 'one')} $name }
}

def 'test batch: sole named assertion required for reachability' [] {
    let marker = 'reachable extents zero control'
    let good = {exit_code: 1, stdout: $'Checking harness test...(char nl)Check x:(char nl) - Description: "($marker)"(char nl) - Status: FAILURE(char nl)VERIFICATION:- FAILED'}
    require-control $good $marker
    assert error {|| require-control ($good | upsert exit_code 124) $marker }
    assert error {|| require-control ($good | upsert exit_code 0) $marker }
    assert error {|| require-control {exit_code: 1, stdout: 'compiler error'} $marker }
    assert error {|| require-control ($good | update stdout { str replace 'VERIFICATION:- FAILED' 'VERIFICATION:- SUCCESSFUL' }) $marker }
    assert error {|| require-control ($good | update stdout { str replace $marker 'different assertion' }) $marker }
    assert error {|| require-control ($good | update stdout { $in + (char nl) + 'Check another:' + (char nl) + ' - Description: "other"' + (char nl) + ' - Status: FAILURE' }) $marker }
    assert error {|| require-control ($good | update stdout { str replace $marker $'prefix ($marker) suffix' }) $marker }
}

def main [] { run-tests }

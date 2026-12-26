#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/kani_damage_partitions.nu [partitions]
use ../ci/kani_tsubo.nu [harnesses]

const ROOT = (path self | path dirname | path join '..' '..')

def 'test pilot: four disjoint intervals cover exactly the original domain' [] {
    let p = (partitions)
    assert equal ($p | length) 4
    assert equal ($p | get name | uniq | length) 4
    for x in 0..15 {
        assert equal ($p | where {|row| $x >= $row.lo and $x <= $row.hi } | length) 1
    }
    assert ($p | all {|row| $row.lo >= 0 and $row.hi <= 15 and $row.lo <= $row.hi })
}

def 'test pilot: baseline proof and registered partitions retain the same contract' [] {
    let source = (open --raw ($ROOT | path join crates fusuma-ui src kani_damage.rs))
    let baseline = ($source | split row 'fn damage_three_rectangles_coverage_and_bounds() {' | get 1 | split row "\n}\n" | first)
    let pilot = ($source | split row 'fn damage_three_partition<const LOW: u8, const HIGH: u8>() {' | get 1 | split row "\n}\n" | first)
    let assumption = "    kani::assume(x[0] >= LOW && x[0] <= HIGH);\n"
    assert equal (($pilot | split row $assumption | length) - 1) 1
    assert equal ($pilot | str replace $assumption '') $baseline
    assert ($baseline | str contains 'let x: [u8; 3] = kani::any();')
    assert ($baseline | str contains 'kani::assume(x[i] <= 15 && y[i] <= 15);')
    assert ($baseline | str contains 'kani::assume((1..=4).contains(&w[i]) && (1..=4).contains(&h[i]));')
    assert equal (($baseline | split row 'kani::assume(' | length) - 1) 2
    for row in (partitions) {
        let signature = (['#[kani::proof]' '#[kani::unwind(6)]' ($'fn ($row.name)' + '() {') ($'    damage_three_partition::<($row.lo), ($row.hi)>' + '();') '}'] | str join (char nl))
        assert ($source | str contains $signature)
    }
    let baseline_names = (harnesses | get name)
    assert ('damage_three_rectangles_coverage_and_bounds' in $baseline_names)
    for row in (partitions) { assert ($row.name not-in $baseline_names) }
}

def 'test pilot: explicit dispatch and separate four-verdict driver' [] {
    let workflow = (open --raw ($ROOT | path join .github workflows kani-tsubo.yml))
    let driver = (open --raw ($ROOT | path join scripts ci kani_damage_partitions.nu))
    let parsed = (open ($ROOT | path join .github workflows kani-tsubo.yml))
    assert equal $parsed.on.workflow_dispatch.inputs.damage_pilot.default false
    assert equal $parsed.on.workflow_dispatch.inputs.damage_pilot.type 'boolean'
    assert equal ($parsed.jobs.kani-engines | get -o if) null
    assert equal ($parsed.jobs.damage-partitions | get if) "github.event_name == 'workflow_dispatch' && inputs.damage_pilot == true"
    assert ($workflow | str contains 'workflow_dispatch:')
    assert ($workflow | str contains 'schedule:')
    assert ($workflow | str contains 'damage_pilot:')
    assert ($workflow | str contains 'default: false')
    assert ($workflow | str contains "if: github.event_name == 'workflow_dispatch' && inputs.damage_pilot == true")
    assert ($workflow | str contains 'kani-engines:')
    assert ($workflow | str contains 'run: nu scripts/ci/kani_tsubo.nu')
    assert ($workflow | str contains 'run: nu scripts/ci/kani_damage_partitions.nu')
    assert ($workflow | str contains 'kani-damage-partitions-${{ github.sha }}-${{ github.run_attempt }}')
    assert ($workflow | str contains 'EXPECTED_SHA: ${{ inputs.expected_sha }}')
    assert (not (($ROOT | path join .github workflows kani-damage-pilot.yml) | path exists))
    assert ($workflow | str contains 'cargo install --locked --version 0.69.0 kani-verifier')
    assert ($driver | str contains 'for p in (partitions)')
    assert ($driver | str contains 'require-verdict $result')
    assert ($driver | str contains '^timeout 600s cargo kani')
    assert ($driver | str contains '$failed | append $p.name')
}

def main [] { run-tests }

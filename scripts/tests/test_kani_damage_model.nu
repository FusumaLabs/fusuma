#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/kani_damage_model.nu [controls model-flags models require-control require-selection require-stub]
use ../ci/kani_tsubo.nu [harnesses]

const ROOT = (path self | path dirname | path join '..' '..')

def 'test model: exact baseline body and registered additive harnesses' [] {
    let source = (open --raw ($ROOT | path join crates fusuma-ui src kani_damage.rs))
    let baseline = ($source | split row 'fn damage_three_rectangles_coverage_and_bounds() {' | get 1 | split row "\n}\n" | first)
    let pilot = ($source | split row 'fn damage_three_nondeterministic_waste() {' | get 1 | split row "\n}\n" | first)
    assert equal $pilot $baseline
    assert ($source | str contains '#[kani::stub(super::waste, pilot_waste)]')
    let stub = ($source | split row 'fn pilot_waste(a: &Rect, b: &Rect) -> u128 {' | get 1 | split row "\n}\n" | first)
    let check_rect = ($source | split row 'fn pilot_check_rect(r: &Rect) {' | get 1 | split row "\n}\n" | first)
    assert (not ($stub | str contains 'kani::assume'))
    assert (not ($check_rect | str contains 'kani::assume'))
    assert ($stub | str contains "    pilot_check_rect(a);\n    pilot_check_rect(b);")
    assert ($check_rect | str contains 'assert!((0..=15).contains(&r.x) && (0..=15).contains(&r.y));')
    assert ($check_rect | str contains 'assert!((1..=19).contains(&r.w) && (1..=19).contains(&r.h));')
    assert ($check_rect | str contains 'assert!(r.right() <= 19 && r.bottom() <= 19);')
    assert ($stub | str contains 'if kani::any()')
    assert ($stub | str contains '1_u128 << 32')
    assert ($source | str contains '#[kani::unwind(6)]')
    assert ($source | str contains 'assert!(r.right() <= 19 && r.bottom() <= 19);')
    assert ($source | str contains 'assert!(waste <= 361);')
    assert ($source | str contains 'assert!(super::area(&a) + super::area(&b) <= 722);')
    let target = ($source | split row 'fn pilot_target<const TARGET: usize>() {' | get 1 | split row "\n}\n" | first)
    let prefix = {|body| $body | split row '    let x: [u8; 3] = kani::any();' | get 1 | split row '    let mut pieces = Pieces::new();' | first }
    assert equal (do $prefix $target) (do $prefix $baseline)
    assert ($baseline | str contains "    for rect in rects {\n        pieces.add(rect);\n        assert!(pieces.as_slice().len() <= MAX_PIECES);\n    }")
    let target_adds = ($target | split row '    let mut pieces = Pieces::new();' | get 1 | split row '    let bounds = pieces.bounds().expect("three nonempty rectangles");' | first)
    let expected_adds = "\n    pieces.add(rects[0]);\n    assert!(pieces.as_slice().len() <= MAX_PIECES);\n    pilot_checked_len(&pieces, 1);\n    pieces.add(rects[1]);\n    assert!(pieces.as_slice().len() <= MAX_PIECES);\n    pilot_checked_len(&pieces, 2);\n    pieces.add(rects[2]);\n    assert!(pieces.as_slice().len() <= MAX_PIECES);\n    pilot_checked_len(&pieces, 3);\n"
    assert equal $target_adds $expected_adds
    let cut = ($source | split row 'fn pilot_checked_len(pieces: &Pieces, bound: usize) {' | get 1 | split row "\n}\n" | first)
    assert equal ($cut | str trim) "let within = pieces.as_slice().len() <= bound;\n    assert!(within, \"pilot checked length bound\");\n    kani::assume(within);"
    for statement in [
        'assert!(pieces.covers(&rect));'
        'assert!(bounds.x <= rect.x && bounds.y <= rect.y);'
        'assert!(bounds.right() >= rect.right() && bounds.bottom() >= rect.bottom());'
    ] {
        assert ($baseline | str contains $statement)
        assert ($target | str contains $statement)
    }
    for pair in [[zero 0] [one 1] [two 2]] {
        let name = $'damage_pilot_target_($pair.0)'
        let call = ('() {' + (char newline) + '    pilot_target::<' + ($pair.1 | into string) + '>();')
        assert ($source | str contains ('fn ' + $name + $call))
        assert ($source | str contains ('fn reach_target_' + $pair.0 + $call))
    }
    assert equal (models) [damage_bounded_real_waste damage_pilot_target_zero damage_pilot_target_one damage_pilot_target_two]
    assert equal (controls | get name) [reach_real_waste reach_target_zero reach_target_one reach_target_two reach_stub_zero reach_stub_large]
    assert ($source | str contains ('fn damage_bounded_real_waste() {' + (char newline) + '    check_bounded_real_waste();'))
    assert ($source | str contains ('fn reach_real_waste() {' + (char newline) + '    check_bounded_real_waste();'))
    let original = (harnesses | get name)
    assert ('damage_three_rectangles_coverage_and_bounds' in $original)
    for name in ((models) | append ((controls) | get name)) { assert ($name not-in $original) }
}

def 'test model: extreme decisions cover every bounded area sum' [] {
    for sum in 2..722 {
        assert (0 * 4 <= $sum)
        assert (4294967296 * 4 > $sum)
    }
}

# Concrete non-touching, in-domain inputs demonstrate that both outcomes of
# the real near-join comparison are reachable. This is not a Kani verdict.
def 'test model: concrete decision witnesses are nonempty' [] {
    let examples = [
        {first_width: 2, second_x: 3, second_width: 2, height: 2, joins: true}
        {first_width: 1, second_x: 2, second_width: 1, height: 1, joins: false}
    ]
    for witness in $examples {
        assert ($witness.second_x > $witness.first_width)
        assert ($witness.second_x + $witness.second_width <= 19)
        let area_sum = (($witness.first_width + $witness.second_width) * $witness.height)
        let union_area = (($witness.second_x + $witness.second_width) * $witness.height)
        let waste = ($union_area - $area_sum)
        assert equal (($waste * 4) <= $area_sum) $witness.joins
    }
}

def 'test model: exact dispatch and required individual verdicts'  [] {
    let workflow = (open ($ROOT | path join .github workflows kani-tsubo.yml))
    let driver = (open --raw ($ROOT | path join scripts ci kani_damage_model.nu))
    assert equal $workflow.on.workflow_dispatch.inputs.damage_pilot.default false
    assert equal $workflow.on.workflow_dispatch.inputs.damage_pilot.type 'boolean'
    assert equal ($workflow.jobs.kani-engines | get -o if) null
    assert equal ($workflow.jobs.damage-model | get if) "github.event_name == 'workflow_dispatch' && inputs.damage_pilot == true"
    assert ($driver | str contains 'for name in (models)')
    assert ($driver | str contains 'require-verdict $result')
    assert ($driver | str contains 'require-selection $result $name')
    assert ($driver | str contains 'require-stub $result')
    assert ($driver | str contains '^timeout 600s cargo kani -p fusuma-ui --harness $name --no-default-features ...$flags')
    assert equal (model-flags damage_three_nondeterministic_waste) ['-Z' 'stubbing']
    for name in ((models | skip 1) | append (controls | get name | skip 1)) {
        assert equal (model-flags $name) ['-Z' 'stubbing']
    }
    assert equal (model-flags damage_bounded_real_waste) []
    assert equal (model-flags reach_real_waste) []
    assert equal (model-flags damage_three_rectangles_coverage_and_bounds) []
    assert ($driver | str contains '$failed | append $name')
}

def 'test model: Kani substring selection identifies exactly one registered proof' [] {
    let files = (glob ($ROOT | path join crates fusuma-ui src '**' '*.rs'))
    let proofs = ($files | each { |path|
        open --raw $path | split row '#[kani::proof]' | skip 1 | each { |chunk|
            $chunk | parse -r '(?m)^fn (?<name>[A-Za-z0-9_]+)\(' | first | get name
        }
    } | flatten)
    for name in ((models) | append ((controls) | get name)) {
        let selected = ($proofs | where { |proof| $proof | str contains $name })
        assert equal $selected [$name]
    }
    let good = {stdout: "Checking harness pieces::kani_damage::damage_bounded_real_waste...\nVERIFICATION:- SUCCESSFUL\n"}
    require-selection $good damage_bounded_real_waste
    let both = {stdout: "Checking harness pieces::kani_damage::reach_real_waste...\nChecking harness pieces::kani_damage::damage_bounded_real_waste...\nVERIFICATION:- SUCCESSFUL\n"}
    assert error {|| require-selection $both damage_bounded_real_waste }
    let wrong = {stdout: "Checking harness pieces::kani_damage::reach_target_zero...\n"}
    assert error {|| require-selection $wrong damage_pilot_target_zero }
    assert error {|| require-selection {stdout: ''} damage_pilot_target_zero }
}

def 'test model: expected failures reject timeouts, build errors and unrelated failures' [] {
    let good = {exit_code: 1, stdout: "Check 1: sample.assertion.1\n\t - Status: FAILURE\n\t - Description: \"reachable target zero\"\nVERIFICATION:- FAILED\n"}
    require-control $good 'reachable target zero'
    assert error {|| require-control ($good | update exit_code 124) 'reachable target zero' }
    assert error {|| require-control ($good | update stdout 'error: compilation failed') 'reachable target zero' }
    assert error {|| require-control $good 'reachable target one' }
    let wrong = {exit_code: 1, stdout: "Check 1: sample.assertion.1\n\t - Status: FAILURE\n\t - Description: \"other failure\"\nCheck 2: sample.assertion.2\n\t - Status: SUCCESS\n\t - Description: \"reachable target zero\"\nVERIFICATION:- FAILED\n"}
    assert error {|| require-control $wrong 'reachable target zero' }
    let two = {exit_code: 1, stdout: ($good.stdout + "\nCheck 2: another.assertion.1\n - Status: FAILURE\n - Description: \"unexpected\"\n")}
    assert error {|| require-control $two 'reachable target zero' }
    let with_stub = ($good | update stdout ($good.stdout + "\n  - Stub: super :: waste -> pilot_waste\n"))
    require-stub $with_stub
    assert error {|| require-stub $good }
}

def main [] { run-tests }

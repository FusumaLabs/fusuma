#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/kani_tsubo.nu [guard require-verdict harnesses]

const ROOT = (path self | path dirname | path join '..' '..')

def 'test kani: exact tracked source required' [] {
    let sha = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'
    guard $sha $sha ''
    assert error {|| guard 'main' $sha '' }
    assert error {|| guard $sha 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb' '' }
    assert error {|| guard $sha $sha ' M crates/tsubo/src/wrap.rs' }
}

def 'test kani: success needs both successful process and verifier verdict' [] {
    require-verdict {exit_code: 0, stdout: 'VERIFICATION:- SUCCESSFUL'}
    assert error {|| require-verdict {exit_code: 1, stdout: 'VERIFICATION:- SUCCESSFUL'} }
    assert error {|| require-verdict {exit_code: 0, stdout: 'harness skipped'} }
    assert error {|| require-verdict {exit_code: 0, stdout: 'VERIFICATION:- FAILED'} }
}

def 'test kani: hosted pin and unavailable forge explicit' [] {
    let w = (open --raw ($ROOT | path join '.github' 'workflows' 'kani-tsubo.yml'))
    let g = (open --raw ($ROOT | path join '.gitea' 'workflows' 'kani-tsubo.yml'))
    let s = (open --raw ($ROOT | path join 'scripts' 'ci' 'kani_tsubo.nu'))
    let proof = (open --raw ($ROOT | path join 'crates' 'tsubo' 'src' 'kani_definite_fill.rs'))
    assert ($w | str contains 'runs-on: ubuntu-24.04')
    assert ($w | str contains 'cargo install --locked --version 0.69.0 kani-verifier')
    assert ($w | str contains 'ref: ${{ github.sha }}')
    assert ($w | str contains 'cargo fetch --locked')
    assert ($g | str contains 'ENVIRONMENT UNAVAILABLE')
    assert ($s | str contains '--harness $h.name')
    assert ($proof | str contains 'super::distribute_definite_fill')
    assert ($w | str contains 'schedule:')
    assert ($w | str contains 'actions/upload-artifact@v7')
    assert ($w | str contains 'if: always()')
    assert ($s | str contains '$failed | append $h.name')
}

def 'test kani: all named engine harnesses are independently recorded' [] {
    let h = (harnesses)
    assert equal ($h | length) 14
    assert equal ($h | get name | uniq | length) 14
    assert equal ($h | where crate == tsubo | length) 8
    for name in [tsubo_extended_batch_short_output_atomic tsubo_extended_batch_short_scratch_atomic tsubo_extended_batch_short_extents_atomic tsubo_extended_batch_late_invalid_atomic tsubo_extended_batch_success_contract] {
        assert equal ($h | where name == $name | length) 1
    }
    assert equal ($h | where crate == sumie | length) 3
    assert equal ($h | where crate == fusuma-ui | length) 2
    assert equal ($h | where crate == fusuma-platform-desktop | get cargo_flags.0) [--no-default-features]
    # Each selected partition uses the same helper and all three other inputs
    # remain symbolic. Requiring all three residues covers every u8 selector.
    let grid = (open --raw ($ROOT | path join 'crates' 'tsubo' 'src' 'kani_extended_grid.rs'))
    let partitions = [
        {name: tsubo_extended_batch_short_output_atomic, selector: '0'}
        {name: tsubo_extended_batch_short_scratch_atomic, selector: '1'}
        {name: tsubo_extended_batch_short_extents_atomic, selector: '2'}
    ]
    for p in $partitions {
        let expected = (['#[cfg(kani)]' '(newline)' '#[kani::proof]' '(newline)' '#[kani::unwind(6)]' '(newline)' 'fn ' $p.name '() {' '(newline)' '    short_batch_is_atomic(' $p.selector ', kani::any(), kani::any(), kani::any());' '(newline)' '}'] | str join | str replace --all '(newline)' (char nl))
        assert ($grid | str contains $expected)
    }
    assert ($grid | str contains 'match which % 3')
    let frame = (open --raw ($ROOT | path join 'crates' 'sumie' 'src' 'cpu' 'frame.rs'))
    let pixel = (open --raw ($ROOT | path join 'crates' 'sumie' 'src' 'cpu' 'pixel.rs'))
    let geometry = (open --raw ($ROOT | path join 'crates' 'tsubo' 'src' 'geometry.rs'))
    assert ($frame | str contains 'mix565(dst, src, alpha)')
    assert ($frame | str contains 'visible(x, len, width)')
    assert ($pixel | str contains 'Rgba8::mix(dst, src, alpha)')
    assert ($geometry | str contains 'a.intersect(&b)')
}

def main [] { run-tests }

#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/mutation_tsubo.nu [validate-inputs selected-count selection-args verify-outcomes]

const ROOT = (path self | path dirname | path join '..' '..')

def 'test mutation: exact SHA clean tree and base required' [] {
    let h = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'
    let b = 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb'
    validate-inputs changed $h $h $b ''
    validate-inputs schedule $h $h '' ''
    assert error {|| validate-inputs changed main $h $b '' }
    assert error {|| validate-inputs changed $h $h $h '' }
    assert error {|| validate-inputs changed $h $h '' '' }
    assert error {|| validate-inputs changed $h $b $b '' }
    assert error {|| validate-inputs schedule $h $h $b '' }
    assert error {|| validate-inputs schedule $h $h '' '?? changed' }
    assert error {|| validate-inputs unknown $h $h '' '' }
}

def 'test mutation: empty and excessive selection fails closed' [] {
    assert equal (selected-count [1 2]) 2
    assert error {|| selected-count [] }
    assert error {|| selected-count (1..51 | each {|x| $x }) }
}

def 'test mutation: survivors timeouts unviable and partial runs are distinct failures' [] {
    let good = {total_mutants: 2, caught: 2, missed: 0, timeout: 0, unviable: 0}
    verify-outcomes $good 2
    for field in [missed timeout unviable] {
        assert error {|| verify-outcomes ($good | upsert $field 1 | upsert caught 1) 2 }
    }
    assert error {|| verify-outcomes $good 3 }
}

def 'test mutation: scope and routing are explicit' [] {
    assert equal (selection-args schedule '/tmp/change') [-f crates/tsubo/src/anchor.rs --shard 1/20]
    assert equal (selection-args changed '/tmp/change') [-f 'crates/tsubo/src/*.rs' --in-diff '/tmp/change']
    let w = (open --raw ($ROOT | path join '.github' 'workflows' 'mutation-tsubo.yml'))
    let g = (open --raw ($ROOT | path join '.gitea' 'workflows' 'mutation-tsubo.yml'))
    let d = (open --raw ($ROOT | path join 'scripts' 'ci' 'mutation_tsubo.nu'))
    assert ($w | str contains 'runs-on: ubuntu-24.04')
    assert ($w | str contains 'cargo-mutants --version 27.1.0 --locked')
    assert ($w | str contains 'fetch-depth: 0')
    assert ($w | str contains 'if: always()')
    assert (not ($w | str contains 'pull_request:'))
    assert ($d | str contains '--baseline run')
    assert ($d | str contains 'merge-base --is-ancestor')
    assert ($g | str contains 'UNAVAILABLE')
    assert ($g | str contains 'exit 1')
}

def main [] { run-tests }

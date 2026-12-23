#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/mutation_tsubo.nu [profiles profile validate-inputs selected-count selection-args verify-outcomes approved-exclusions]
use ../ci/mutation_summary.nu [verify]

const ROOT = (path self | path dirname | path join '..' '..')

def 'test mutation: exact SHA clean tree and base required' [] {
    let h = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'
    let b = 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb'
    validate-inputs changed $h $h $b '' 8 8
    validate-inputs schedule $h $h '' '' 64 64
    assert error {|| validate-inputs changed main $h $b '' 1 8 }
    assert error {|| validate-inputs changed $h $h $h '' 1 8 }
    assert error {|| validate-inputs changed $h $b $b '' 1 8 }
    assert error {|| validate-inputs schedule $h $h $b '' 1 64 }
    assert error {|| validate-inputs schedule $h $h '' '?? changed' 1 64 }
    assert error {|| validate-inputs changed $h $h $b '' 9 8 }
    assert error {|| validate-inputs schedule $h $h '' '' 1 8 }
    assert error {|| profile unknown }
}

def 'test mutation: empty selection is explicit and excess selection fails closed' [] {
    assert equal (selected-count []) 0
    assert equal (selected-count [1 2]) 2
    assert error {|| selected-count (1..251 | each {|x| $x }) }
}

def 'test mutation: survivors timeouts unviable and partial runs are distinct failures' [] {
    let good = {total_mutants: 2, caught: 2, missed: 0, timeout: 0, unviable: 0}
    verify-outcomes $good 2
    for field in [missed timeout unviable] {
        assert error {|| verify-outcomes ($good | upsert $field 1 | upsert caught 1) 2 }
    }
    assert error {|| verify-outcomes $good 3 }
}

def 'test mutation: scopes features full cycle and PR routing are explicit' [] {
    assert equal (profiles | get name) [tsubo sumie-core sumie-text-icons sumie-gpu-unit]
    let t = (selection-args schedule '/tmp/change' (profile tsubo) 64 64)
    assert ('crates/tsubo/src/**/*.rs' in $t)
    assert ('64/64' in $t)
    let s = (selection-args changed '/tmp/change' (profile sumie-text-icons) 1 8)
    assert ('text,icons,bitmap-color' in $s)
    assert ('--in-diff' in $s)
    assert ('1/8' in $s)
    assert ('gpu-profile,icons,bitmap-color' in (selection-args schedule '' (profile sumie-gpu-unit) 1 64))
    let w = (open --raw ($ROOT | path join '.github' 'workflows' 'mutation-tsubo.yml'))
    let g = (open --raw ($ROOT | path join '.gitea' 'workflows' 'mutation-tsubo.yml'))
    let d = (open --raw ($ROOT | path join 'scripts' 'ci' 'mutation_tsubo.nu'))
    assert ($w | str contains 'runs-on: ubuntu-24.04')
    assert ($w | str contains 'cargo-mutants --version 27.1.0 --locked')
    assert ($w | str contains 'fetch-depth: 0')
    assert ($w | str contains 'MUTATION_PR_ENABLED')
    assert ($w | str contains 'max-parallel: 4')
    assert ($w | str contains 'if: always()')
    assert ($d | str contains '--baseline run')
    assert ($d | str contains 'NO_MUTANTS_SELECTED')
    assert ($d | str contains 'merge-base --is-ancestor')
    assert ($g | str contains 'UNAVAILABLE')
    assert ($g | str contains 'error make')
}

def 'test mutation: reviewed exclusions are exact and fail closed when stale' [] {
    let blob = ('a' | fill -a right -c 'a' -w 40)
    let m = {name: 'file.rs:7:1: replace a.b[c]+ with 0', file: file.rs, diff: 'example mutation'}
    let entry = {profile: tsubo, name: $m.name, reason: 'This branch is unreachable by construction for every valid input.', review: 'https://example.test/review/1', source_blob: $blob, diff_sha256: ($m.diff | hash sha256)}
    let ledger = {schema: 1, entries: [$entry]}
    let result = (approved-exclusions $ledger tsubo [$m] {|_| $blob })
    assert equal $result.0 '--exclude-re'
    assert ($m.name =~ $result.1)
    assert (not ('fileXrs:7:1: replace aXbcccc with 0' =~ $result.1))
    assert error {|| approved-exclusions ($ledger | upsert entries [$entry $entry]) tsubo [$m] {|_| $blob } }
    assert error {|| approved-exclusions $ledger tsubo [$m] {|_| 'changed' } }
    assert error {|| approved-exclusions $ledger tsubo [] {|_| $blob } }
    assert error {|| approved-exclusions ($ledger | upsert entries [($entry | upsert diff_sha256 ('b' | fill -a right -c 'b' -w 64))]) tsubo [$m] {|_| $blob } }
    assert error {|| approved-exclusions ($ledger | upsert entries [($entry | upsert reason 'equivalent')]) tsubo [$m] {|_| $blob } }
    assert error {|| approved-exclusions ($ledger | upsert entries [($entry | upsert profile typo)]) tsubo [$m] {|_| $blob } }
}

def 'test mutation: aggregate requires all profiles and nonempty evidence' [] {
    let h = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'
    let rows = ([tsubo sumie-core sumie-text-icons sumie-gpu-unit] | each {|name|
        1..8 | each {|n| {head: $h, mode: changed, profile: $name, shard: $n, shards: 8, status: ALL_SELECTED_CAUGHT, selected: 1} }
    } | flatten)
    assert equal ((verify $rows $h changed).selected) 32
    assert error {|| verify ($rows | skip 1) $h changed }
    assert error {|| verify ($rows | update 0 ($rows.1)) $h changed }
    assert error {|| verify ($rows | each {|r| $r | upsert status NO_MUTANTS_SELECTED | upsert selected 0 }) $h changed }
    assert error {|| verify ($rows | update 0 ($rows.0 | upsert head 'wrong')) $h changed }
    assert error {|| verify ($rows | update 0 ($rows.0 | upsert status FAILED)) $h changed }
}

def main [] { run-tests }

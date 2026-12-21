#!/usr/bin/env nu
# Pure in-memory fixtures; never invoke Cargo or access a registry.
use std/assert
use runner.nu *
use ../project.nu [PUBLISH]
use ../registry/consumer_receipt.nu [check-receipt recheck-receipt prefix-plan]

def rejected [body: closure] { try { do $body | ignore; false } catch { true } }

export def fixture [] {
    let rev = ('a' | fill -w 40 -c 'a')
    let digest = ('b' | fill -w 64 -c 'b')
    let index = ('c' | fill -w 64 -c 'c')
    let expected = {revision: $rev, version: '0.3.1', archive_sha256: $digest, index_sha256: $index, consumer_root: '/fixture/consumer', registry: '/fixture/registry', cargo_home: '/fixture/home', target: '/fixture/target', cargo_version: 'cargo 1.90.0 (840b83a10 2025-07-30)', rustc_version: 'rustc 1.90.0 (1159e78c4 2025-09-14)', cargo_sha256: ('d' | fill -w 64 -c 'd'), rustc_sha256: ('e' | fill -w 64 -c 'e')}
    let source = ('fn main() {}' + "\n" | into binary)
    let manifest = ('[package]
name = "candidate-consumer"
version = "0.0.0"
edition = "2021"
[workspace]
[dependencies]
tsubo = { version = "=0.3.1", default-features = false }
' | into binary)
    let lock = ($'version = 4
[[package]]
name = "candidate-consumer"
version = "0.0.0"
dependencies = ["tsubo"]
[[package]]
name = "tsubo"
version = "0.3.1"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "($digest)"
' | into binary)
    let config = ('[source.crates-io]
replace-with = "candidate"
[source.candidate]
local-registry = "/fixture/registry"
[net]
offline = true
' | into binary)
    let reg = 'registry+https://github.com/rust-lang/crates.io-index'
    let root = 'path+file:///fixture/consumer#candidate-consumer@0.0.0'
    let depid = $'($reg)#tsubo@0.3.1'
    let depspec = {name: 'tsubo', source: $reg, req: '=0.3.1', kind: null, rename: null, optional: false, uses_default_features: false, features: [], target: null, registry: null}
    let meta = {packages: [
        {name: 'candidate-consumer', version: '0.0.0', id: $root, source: null, manifest_path: '/fixture/consumer/Cargo.toml', dependencies: [$depspec]}
        {name: 'tsubo', version: '0.3.1', id: $depid, source: $reg, manifest_path: '/fixture/home/registry/src/localhash/tsubo-0.3.1/Cargo.toml', dependencies: [{name: 'taffy', source: $reg, kind: 'dev'}]}
    ], workspace_members: [$root], workspace_root: '/fixture/consumer', resolve: {root: $root, nodes: [
        {id: $root, dependencies: [$depid], deps: [{name: 'tsubo', pkg: $depid, dep_kinds: [{kind: null, target: null}]}], features: []}
        {id: $depid, dependencies: [], deps: [], features: []}
    ]}}
    let metadata = ($meta | to json --raw | into binary)
    let artifacts = {manifest: ($manifest | hash sha256), lock: ($lock | hash sha256), metadata: ($metadata | hash sha256), config: ($config | hash sha256), source: ($source | hash sha256)}
    let record = {schema: 'fusuma-offline-prefix-receipt-v1', revision: $rev, version: '0.3.1', prefix: 1, crates: ['tsubo'], index_sha256: $index, cargo_version: $expected.cargo_version, rustc_version: $expected.rustc_version, cargo_sha256: $expected.cargo_sha256, rustc_sha256: $expected.rustc_sha256, cwd: $expected.consumer_root, argv: ['cargo' '+1.90' 'metadata' '--offline' '--locked' '--format-version' '1'], environment: {CARGO_NET_OFFLINE: 'true', RUSTUP_TOOLCHAIN: '1.90', CARGO_HOME: $expected.cargo_home, CARGO_TARGET_DIR: $expected.target}, exit_code: 0, artifacts: $artifacts}
    {expected: $expected, evidence: {receipt: ($record | to json --raw | into binary), manifest: $manifest, lock: $lock, metadata: $metadata, config: $config, source: $source}}
}

export def rebind [f: record, key: string, value: binary] {
    let receipt = ($f.evidence.receipt | decode utf-8 | from json --strict)
    let artifacts = ($receipt.artifacts | upsert $key ($value | hash sha256))
    let changed = ($receipt | update artifacts $artifacts | to json --raw | into binary)
    $f | update evidence ($f.evidence | upsert $key $value | update receipt $changed)
}

def edit-receipt [f: record, field: string, value: any] {
    let receipt = ($f.evidence.receipt | decode utf-8 | from json --strict | update $field $value | to json --raw | into binary)
    $f | update evidence.receipt $receipt
}

def 'test consumer receipt: valid self-reported prefix and unrun plan' [] {
    let f = (fixture)
    let result = (check-receipt $f.evidence $f.expected)
    assert equal $result.evidence $f.evidence
    assert equal $result.outcome 'self-reported-consistency-only'
    assert equal (recheck-receipt $result $f.evidence).evidence $f.evidence
    let plan = (prefix-plan)
    assert equal ($plan | length) 21
    assert equal $plan.0.crates ['tsubo']
    assert equal $plan.20.crates $PUBLISH
    assert ($plan | all {|row| $row.status == 'not-run' })
}

def 'test consumer receipt: command and independently supplied identity must match' [] {
    let f = (fixture)
    let cases = [
        (edit-receipt $f revision ('d' | fill -w 40 -c 'd'))
        (edit-receipt $f version '0.9.9')
        (edit-receipt $f prefix 2)
        (edit-receipt $f crates ['tsubo' 'fusuma-render'])
        (edit-receipt $f index_sha256 ('d' | fill -w 64 -c 'd'))
        (edit-receipt $f cargo_version 'cargo 1.91.0 (wrong)')
        (edit-receipt $f rustc_version 'rustc 1.89.0 (wrong)')
        (edit-receipt $f cargo_sha256 ('0' | fill -w 64 -c '0'))
        (edit-receipt $f rustc_sha256 ('0' | fill -w 64 -c '0'))
        (edit-receipt $f cwd '/elsewhere')
        (edit-receipt $f argv ['cargo' 'metadata'])
        (edit-receipt $f exit_code 1)
        (edit-receipt $f environment {CARGO_NET_OFFLINE: 'false'})
    ]
    for case in $cases { assert (rejected { check-receipt $case.evidence $case.expected }) }
}

def 'test consumer receipt: rejects consumer patch path git and source changes' [] {
    let f = (fixture)
    let manifest = ($f.evidence.manifest | decode utf-8)
    for extra in ['\n[patch.crates-io]\ntsubo = { path = "../local" }\n' '\n[replace]\n"tsubo:0.3.1" = { git = "https://invalid" }\n'] {
        let altered = (($manifest + ($extra | str replace --all '\n' (char nl))) | into binary)
        let case = (rebind $f manifest $altered)
        assert (rejected { check-receipt $case.evidence $case.expected })
    }
    for override in ['path = "../tsubo"' 'git = "https://invalid"' 'version = "=0.3.1", registry = "other"'] {
        let altered = ($manifest | str replace 'version = "=0.3.1", default-features = false' $override | into binary)
        let case = (rebind $f manifest $altered)
        assert (rejected { check-receipt $case.evidence $case.expected })
    }
    let case = (rebind $f source ('fn main() { evil(); }' | into binary))
    assert (rejected { check-receipt $case.evidence $case.expected })
}

def 'test consumer receipt: config and artifact hashes must match' [] {
    let f = (fixture)
    let altered = ($f.evidence.config | decode utf-8 | str replace 'offline = true' 'offline = false' | into binary)
    let case = (rebind $f config $altered)
    assert (rejected { check-receipt $case.evidence $case.expected })
    let altered = ($f.evidence.lock | bytes add 0x[20])
    let case = ($f | update evidence.lock $altered)
    assert (rejected { check-receipt $case.evidence $case.expected })
    let checked = (check-receipt $f.evidence $f.expected)
    assert (rejected { recheck-receipt $checked $case.evidence })
    let changed = (rebind $f manifest ($f.evidence.manifest | bytes add 0x[0a]))
    check-receipt $changed.evidence $changed.expected | ignore
    assert (rejected { recheck-receipt $checked $changed.evidence })
}

def 'test consumer receipt: metadata graph and sources must match lock' [] {
    let f = (fixture)
    let meta = ($f.evidence.metadata | decode utf-8 | from json --strict)
    let cases = [
        ($meta | update packages.1.source 'git+https://invalid')
        ($meta | update packages.1.version '0.2.0')
        ($meta | update packages.1.manifest_path '/other/tsubo-0.3.1/Cargo.toml')
        ($meta | update packages.1.manifest_path '/fixture/home/registry/src/localhash/../tsubo-0.3.1/Cargo.toml')
        ($meta | update packages.0.manifest_path '/other/Cargo.toml')
        ($meta | update packages.0 ($meta.packages.0 | reject source))
        ($meta | update workspace_root '/other')
        ($meta | update resolve.nodes.0.dependencies [])
        ($meta | update resolve.nodes.0.deps [])
        ($meta | update resolve.nodes.1.features ['unexpected'])
        ($meta | update packages.0.dependencies.0.source null)
        ($meta | update packages.0.dependencies.0 ($meta.packages.0.dependencies.0 | reject kind))
        ($meta | update packages.1.dependencies.0.kind 'normal')
        ($meta | update packages ($meta.packages | append $meta.packages.1))
    ]
    for value in $cases {
        let case = (rebind $f metadata ($value | to json --raw | into binary))
        assert (rejected { check-receipt $case.evidence $case.expected })
    }
}

def 'test consumer receipt: lock source checksum and duplicate versions fail' [] {
    let f = (fixture)
    let lock = ($f.evidence.lock | decode utf-8)
    for value in [
        ($lock | str replace $f.expected.archive_sha256 ('d' | fill -w 64 -c 'd'))
        ($lock | str replace 'registry+https://github.com/rust-lang/crates.io-index' 'git+https://invalid')
        ($lock | str replace 'version = "0.3.1"' 'version = "0.2.0"')
        ($lock + "\n[[package]]\nname = \"tsubo\"\nversion = \"0.1.0\"\n")
    ] {
        let case = (rebind $f lock ($value | into binary))
        assert (rejected { check-receipt $case.evidence $case.expected })
    }
}

def 'test consumer receipt: invalid policy paths digests and limits rejected' [] {
    let f = (fixture)
    for expected in [
        ($f.expected | update revision 'short')
        ($f.expected | update archive_sha256 'bad')
        ($f.expected | update index_sha256 'bad')
        ($f.expected | update cargo_sha256 'bad')
        ($f.expected | update rustc_sha256 'bad')
        ($f.expected | update consumer_root '/fixture/../unsafe')
        ($f.expected | update registry '/fixture/consumer/nested')
        ($f.expected | update cargo_home '/fixture/consumer')
        ($f.expected | update cargo_version 'cargo 9.0.0 (fake)')
    ] {
        assert (rejected { check-receipt $f.evidence $expected })
    }
    let fake = (edit-receipt $f cargo_version 'cargo 9.0.0 (fake)')
    let fake = ($fake | update expected.cargo_version 'cargo 9.0.0 (fake)')
    assert (rejected { check-receipt $fake.evidence $fake.expected })
    let huge = ('x' | fill -w 1048577 -c 'x' | into binary)
    let oversized = (rebind $f metadata $huge)
    assert (rejected { check-receipt $oversized.evidence $oversized.expected })
}

def 'test consumer receipt: duplicate JSON keys fail closed' [] {
    let f = (fixture)
    let receipt = ($f.evidence.receipt | decode utf-8 | str replace '{' '{"schema":"false",' | into binary)
    let case = ($f | update evidence.receipt $receipt)
    assert (rejected { check-receipt $case.evidence $case.expected })
    let metadata = ($f.evidence.metadata | decode utf-8 | str replace '{' '{"packages":[],' | into binary)
    let case = (rebind $f metadata $metadata)
    assert (rejected { check-receipt $case.evidence $case.expected })
}

def main [] { run-tests }

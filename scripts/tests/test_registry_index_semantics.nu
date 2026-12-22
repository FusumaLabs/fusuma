#!/usr/bin/env nu
# Synthetic pure metadata only: no Cargo, network, extraction or staging.
use std/assert
use runner.nu *
use ../registry/index_semantics.nu [check-index-config compare-published-features check-snapshot-semantics]

def rejected [body: closure] { try { do $body | ignore; false } catch { true } }
def fixture [] {
    let manifest = {package: {name: demo, version: '1.0.0', links: 'native'}, features: {default: [plain], plain: [], advanced: ['dep:foo' 'foo?/std']}}
    let row = {name: demo, vers: '1.0.0', links: 'native', v: 2, features: {default: [plain], plain: []}, features2: {advanced: ['foo?/std' 'dep:foo']}}
    let config = ('{"dl":"https://registry.invalid/{crate}/{version}/download","api":"https://registry.invalid","auth-required":false}' | into binary)
    let snapshot = [{path: 'config.json', bytes: $config} {path: 'de/mo/demo', bytes: ($row | to json --raw | into binary)}]
    {manifest: $manifest, row: $row, config: $config, snapshot: $snapshot}
}

def 'test index semantics: explicit v2 partition and approved literal config' [] {
    let f = (fixture)
    let got = (check-snapshot-semantics $f.snapshot $f.manifest 'https://registry.invalid/{crate}/{version}/download' 'https://registry.invalid')
    assert equal $got.outcome 'snapshot-literal-consistency-only'
    assert equal $got.features.schema 2
    compare-published-features $f.manifest $f.row | ignore
    let simple = {package: {name: demo, version: '1.0.0'}}
    let row = {name: demo, vers: '1.0.0', features: {}}
    assert equal (compare-published-features $simple $row).schema 1
    check-index-config ('{"dl":"https://local.invalid"}' | into binary) 'https://local.invalid' null | ignore
}

def 'test index semantics: config rejects mismatches duplicates and unsupported fields' [] {
    let f = (fixture)
    assert (rejected { check-index-config $f.config 'https://other.invalid' 'https://registry.invalid' })
    assert (rejected { check-index-config $f.config 'https://registry.invalid/{crate}/{version}/download' null })
    assert (rejected { check-index-config ('{"dl":"https://local.invalid","auth-required":true}' | into binary) 'https://local.invalid' null })
    assert (rejected { check-index-config ('{"dl":"https://local.invalid","auth-required":null}' | into binary) 'https://local.invalid' null })
    assert (rejected { check-index-config ('{"dl":"https://local.invalid","api":null}' | into binary) 'https://local.invalid' null })
    assert (rejected { check-index-config ('{"dl":"https://local.invalid","dl":"https://local.invalid"}' | into binary) 'https://local.invalid' null })
    assert (rejected { check-index-config ('{"dl":"https://local.invalid","other":1}' | into binary) 'https://local.invalid' null })
    assert (rejected { check-index-config ('{}' | into binary) 'https://local.invalid' null })
}

def 'test index semantics: feature mismatch schema links and malformed data fail closed' [] {
    let f = (fixture)
    let cases = [
        ($f.row | update features2.advanced ['dep:foo'])
        ($f.row | update features2.advanced ['dep:foo' 'dep:foo'])
        ($f.row | update features2.advanced 'dep:foo')
        ($f.row | upsert features.advanced ['dep:foo' 'foo?/std'])
        ($f.row | update v 1)
        ($f.row | update v 3)
        ($f.row | update v null)
        ($f.row | update features2 null)
        ($f.row | update links null)
        ($f.row | update vers '2.0.0')
        ($f.row | reject features2)
        ($f.row | reject features)
    ]
    for row in $cases { assert (rejected { compare-published-features $f.manifest $row }) }
    let wrong = ($f.manifest | update features.advanced ['dep:bar'])
    assert (rejected { compare-published-features $wrong $f.row })
}

def 'test index semantics: snapshot identity must match exactly once' [] {
    let f = (fixture)
    let dl = 'https://registry.invalid/{crate}/{version}/download'
    let api = 'https://registry.invalid'
    assert (rejected { check-snapshot-semantics ($f.snapshot | drop) $f.manifest $dl $api })
    assert (rejected { check-snapshot-semantics ($f.snapshot | append $f.snapshot.0) $f.manifest $dl $api })
    assert (rejected { check-snapshot-semantics ($f.snapshot | update 1.path 'bad/demo') $f.manifest $dl $api })
    let duplicated = ($f.snapshot | update 1.bytes ($'($f.row | to json --raw)\n($f.row | to json --raw)' | into binary))
    assert (rejected { check-snapshot-semantics $duplicated $f.manifest $dl $api })
}

def main [] { run-tests }

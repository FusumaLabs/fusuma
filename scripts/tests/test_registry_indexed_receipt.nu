#!/usr/bin/env nu
# Synthetic fixtures; no Cargo, network or registry staging.
use std/assert
use runner.nu *
use ../project.nu [PUBLISH]
use ../registry/index_identity.nu [index-path verify-index]
use ../registry/indexed_receipt.nu [snapshot-fingerprint draft-prefix-jobs validated-prefix-jobs check-indexed-receipt recheck-indexed-receipt]
use test_registry_archive.nu
use test_registry_consumer_receipt.nu

def rejected [body: closure] { try { do $body | ignore; false } catch { true } }

def draft-snapshot [] {
    $PUBLISH | each {|name|
        {path: (index-path $name), bytes: ({name: $name, vers: '1.2.3', deps: []} | to json --raw | into binary)}
    }
}

def 'test indexed receipt: fingerprint is canonical exact and duplicate safe' [] {
    let a = [{path: 'ab/cd/abcd', bytes: 0x[0001]} {path: 'config.json', bytes: 0x[ff]}]
    let hash = (snapshot-fingerprint $a)
    assert equal ($hash | str length) 64
    assert equal (snapshot-fingerprint ($a | reverse)) $hash
    assert ((snapshot-fingerprint ($a | update 0.bytes 0x[0002])) != $hash)
    assert ((snapshot-fingerprint ($a | update 0.path 'ab/cd/abce')) != $hash)
    assert (rejected { snapshot-fingerprint ($a | append $a.0) })
    assert (rejected { snapshot-fingerprint ($a | update 0.path '../bad') })
}

def 'test indexed receipt: 21 draft jobs preserve ordered pins and edge constraints' [] {
    let s = (draft-snapshot)
    let pos = ($s | enumerate | where item.path == (index-path 'fusuma-render') | first | get index)
    let dep = {name: 'layout_alias', package: 'tsubo', req: '^1.2', kind: 'dev', optional: false, default_features: true, features: ['alloc'], target: 'cfg(unix)', registry: null}
    let row = {name: 'fusuma-render', vers: '1.2.3', deps: [$dep]}
    let s = ($s | enumerate | each {|x| if $x.index == $pos { $x.item | update bytes ($row | to json --raw | into binary) } else { $x.item } })
    let jobs = (draft-prefix-jobs $s '1.2.3')
    assert equal ($jobs | length) 21
    assert equal $jobs.0.crates ['tsubo']
    assert equal $jobs.1.crates ['tsubo' 'fusuma-render']
    assert equal $jobs.20.crates $PUBLISH
    assert equal $jobs.1.constraints [{alias: 'layout_alias', package: 'tsubo', req: '^1.2', kind: 'dev', optional: false, default_features: true, features: ['alloc'], target: 'cfg(unix)'}]
    assert ($jobs | all {|j| $j.status == 'not-run' and $j.exact_version == '1.2.3' })
}

def 'test indexed receipt: drafts fail closed for absent malformed and forward edges' [] {
    let s = (draft-snapshot)
    let pos = ($s | enumerate | where item.path == (index-path 'tsubo') | first | get index)
    let forward = {name: 'fusuma-render', package: null, req: '^1', kind: 'normal', optional: false, default_features: true, features: [], target: null, registry: null}
    let rows = [
        {name: 'tsubo', vers: '1.2.3', deps: [$forward]}
        {name: 'tsubo', vers: '1.2.3'}
        {name: 'tsubo', vers: '1.2.3', deps: [{name: 'bad'}]}
    ]
    let changed = ($rows | each {|row| $s | enumerate | each {|x| if $x.index == $pos { $x.item | update bytes ($row | to json --raw | into binary) } else { $x.item } } })
    let cases = ($changed | append [($s | enumerate | where index != $pos | get item)])
    for value in $cases { assert (rejected { draft-prefix-jobs $value '1.2.3' }) }
}

def setup [] {
    let f = (test_registry_archive fixture)
    let archive = (test_registry_archive check $f)
    let index = ($f.registry | path join 'index')
    mkdir $index
    for name in $PUBLISH {
        let file = ($index | path join (index-path $name))
        mkdir ($file | path dirname)
        {name: $name, vers: '1.2.3', cksum: ($archive.manifest.value.packages | get $name), yanked: false, deps: []} | to json --raw | save --raw $file
    }
    let indexed = (verify-index $archive)
    mut template = (test_registry_consumer_receipt fixture)
    let old = $template.expected.archive_sha256
    let sha = $archive.manifest.value.packages.tsubo
    let fingerprint = (snapshot-fingerprint $indexed.snapshot)
    let registry = ($f.registry | path expand --strict)
    for key in ['manifest' 'metadata' 'lock'] {
        mut text = ($template.evidence | get $key | decode utf-8 | str replace --all '0.3.1' '1.2.3')
        if $key == 'lock' { $text = ($text | str replace --all $old $sha) }
        $template = (test_registry_consumer_receipt rebind $template $key ($text | into binary))
    }
    let config = ($template.evidence.config | decode utf-8 | str replace '/fixture/registry' $registry | into binary)
    $template = (test_registry_consumer_receipt rebind $template config $config)
    let expected = ($template.expected | update revision $f.revision | update version '1.2.3' | update archive_sha256 $sha | update index_sha256 $fingerprint | update registry $registry)
    let claim = ($template.evidence.receipt | decode utf-8 | from json --strict | update revision $f.revision | update version '1.2.3' | update index_sha256 $fingerprint | to json --raw | into binary)
    {f: $f, indexed: $indexed, expected: $expected, evidence: ($template.evidence | update receipt $claim)}
}

def 'test indexed receipt: bound receipt rejects wrong policy and later index mutation' [] {
    let t = (setup)
    let accepted = (check-indexed-receipt $t.indexed $t.evidence $t.expected)
    assert equal $accepted.receipt.outcome 'self-reported-consistency-only'
    let plan = (validated-prefix-jobs $t.indexed)
    assert equal ($plan.jobs | length) 21
    assert equal $plan.index_sha256 $t.expected.index_sha256
    assert equal $plan.outcome 'not-run'
    assert ($plan.jobs | all {|job| $job.status == 'not-run' })
    let bad = ($t.expected | update index_sha256 ('0' | fill -w 64 -c '0'))
    assert (rejected { check-indexed-receipt $t.indexed $t.evidence $bad })
    let bad = ($t.expected | update archive_sha256 ('0' | fill -w 64 -c '0'))
    assert (rejected { check-indexed-receipt $t.indexed $t.evidence $bad })
    let bad = ($t.expected | update revision ('0' | fill -w 40 -c '0'))
    assert (rejected { check-indexed-receipt $t.indexed $t.evidence $bad })
    let bad = ($t.expected | update registry '/fixture/wrong')
    assert (rejected { check-indexed-receipt $t.indexed $t.evidence $bad })
    let changed = ($t.evidence | update source ('tampered' | into binary))
    assert (rejected { recheck-indexed-receipt $accepted $changed })
    let path = ($t.f.registry | path join 'index' (index-path 'tsubo'))
    ' ' | save --append --raw $path
    assert (rejected { recheck-indexed-receipt $accepted $t.evidence })
}

def main [] { run-tests }

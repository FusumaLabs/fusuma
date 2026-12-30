#!/usr/bin/env nu
# Synthetic complete binding chain only. No Cargo, network, staging or publish.
use std/assert
use runner.nu *
use ../project.nu [PUBLISH]
use ../registry/index_identity.nu [index-path verify-index]
use ../registry/third_party_adapter.nu [verify-third-party]
use ../registry/archive_contents.nu [verify-archive-contents recheck-archive-contents]
use ../registry/prefix_graph.nu [check-bound-prefix-graph]
use ../registry/offline_rehearsal.nu [bound-input-fingerprints check-rehearsal-inputs]
use ../registry/indexed_receipt.nu [snapshot-fingerprint]
use test_registry_archive.nu

const REGISTRY = 'registry+https://github.com/rust-lang/crates.io-index'

def rejected [body: closure] { try { do $body | ignore; false } catch { true } }

# Construct a genuine small third-party tarball, then the existing 21-archive,
# Git attribution and index fixtures. All bytes are synthetic and local.
def fixture [mismatched_manifest: bool] {
    let root = $'/tmp/sumie/registry-bound-graph-(random uuid)'
    let build = ($root | path join 'build')
    let third = ($root | path join 'third')
    mkdir ($build | path join 'leaf-2.0.0') $third
    let base = '[package]
name = "leaf"
version = "2.0.0"
'
    let manifest = if $mismatched_manifest { $'($base)[dependencies]
ghost = "1"
' } else { $base }
    $manifest | save --raw ($build | path join 'leaf-2.0.0' 'Cargo.toml')
    let file = ($third | path join 'leaf-2.0.0.crate')
    let tar = (do { ^tar -C $build -czf $file 'leaf-2.0.0' } | complete)
    if $tar.exit_code != 0 { error make {msg: $'fixture tar failed: ($tar.stderr)'} }
    let checksum = (open --raw $file | hash sha256)
    let workspace_lock = $'version = 4
[[package]]
name = "leaf"
version = "2.0.0"
source = "($REGISTRY)"
checksum = "($checksum)"
'
    let f = (test_registry_archive fixture $workspace_lock)
    let archive = (test_registry_archive check $f)
    let index = ($f.registry | path join 'index')
    mkdir $index
    for name in $PUBLISH {
        let path = ($index | path join (index-path $name))
        mkdir ($path | path dirname)
        {name: $name, vers: '1.2.3', cksum: ($archive.manifest.value.packages | get $name), yanked: false, deps: []} | to json --raw | save --raw $path
    }
    let leaf_index = ($index | path join (index-path 'leaf'))
    mkdir ($leaf_index | path dirname)
    {name: leaf, vers: '2.0.0', cksum: $checksum, yanked: false, deps: []} | to json --raw | save --raw $leaf_index
    let indexed = (verify-index $archive)
    let inventory = (verify-third-party $indexed $third)
    {root: $root, fixture: $f, third: $third, leaf: $file, leaf_index: $leaf_index, inventory: $inventory}
}

# A synthetic prefix-1 Cargo-like graph bound to the checksums in content.
# The workspace-lock-only leaf is intentionally absent from this consumer;
# its archive is nevertheless inspected by the bound content gate.
def graph [f: record] {
    let consumer = '/fixture/consumer'
    let home = '/fixture/home'
    let root = $'path+file://($consumer)#candidate-consumer@0.0.0'
    let id = $'($REGISTRY)#tsubo@1.2.3'
    let checksum = $f.content.inventory.index.archives.manifest.value.packages.tsubo
    let lock = $'version = 4
[[package]]
name = "candidate-consumer"
version = "0.0.0"
dependencies = ["tsubo"]
[[package]]
name = "tsubo"
version = "1.2.3"
source = "($REGISTRY)"
checksum = "($checksum)"
'
    let direct = {name: tsubo, source: $REGISTRY, req: '=1.2.3', kind: null, rename: null, target: null, registry: null, path: null, optional: false, uses_default_features: false, features: []}
    let packages = [
        {name: candidate-consumer, version: '0.0.0', id: $root, source: null, manifest_path: $'($consumer)/Cargo.toml', dependencies: [$direct]}
        {name: tsubo, version: '1.2.3', id: $id, source: $REGISTRY, manifest_path: $'($home)/registry/src/local/tsubo-1.2.3/Cargo.toml'}
    ]
    let nodes = [
        {id: $root, dependencies: [$id], deps: [{name: tsubo, pkg: $id, dep_kinds: [{kind: null, target: null}]}], features: []}
        {id: $id, dependencies: [], deps: [], features: []}
    ]
    {consumer: $consumer, home: $home, lock: ($lock | into binary), metadata: ({workspace_root: $consumer, workspace_members: [$root], packages: $packages, resolve: {root: $root, nodes: $nodes}} | to json --raw | into binary)}
}

def check [content: record, g: record] {
    check-bound-prefix-graph $content 1 $g.lock $g.metadata $g.consumer $g.home
}

def 'test bound graph: full synthetic chain checks and rejects changed evidence' [] {
    let f = (fixture false)
    let content = (verify-archive-contents $f.inventory)
    let g = (graph ($f | upsert content $content))
    assert equal $content.outcome 'content-consistency-only'
    assert equal ($content.contents | length) 22
    assert equal (recheck-archive-contents $content) $content
    # Compare against independently read bytes, not another projection of the
    # same retained fields. All files here are synthetic fixtures.
    let fingerprints = (bound-input-fingerprints $content)
    let approval = (open --raw $f.fixture.receipt | into binary)
    let inventory = (open --raw $f.fixture.manifest | into binary)
    let source_lock = (open --raw ($f.fixture.repo | path join Cargo.lock) | into binary)
    assert equal $fingerprints.approval_sha256 ($approval | hash sha256)
    assert equal $fingerprints.archive_inventory_sha256 ($inventory | hash sha256)
    assert equal $fingerprints.source_lock_sha256 ($source_lock | hash sha256)
    assert equal $fingerprints.index_snapshot_sha256 (snapshot-fingerprint $content.inventory.index.snapshot)
    check-rehearsal-inputs {inputs: $fingerprints} $approval $inventory $source_lock $content.inventory.index.snapshot | ignore
    let checked = (check $content $g)
    assert equal $checked.outcome 'self-reported-graph-consistency-only'
    assert equal $checked.ordinal 1
    assert equal $checked.crates ['tsubo']
    assert equal $checked.lock_sha256 ($g.lock | hash sha256)
    assert equal $checked.metadata_sha256 ($g.metadata | hash sha256)
    assert (not ($f.fixture.output | path exists -n))

    # Graph errors and fabricated retained contents must not be accepted.
    let wrong = ($g | update lock (($g.lock | decode utf-8 | str replace 'tsubo' 'missing') | into binary))
    assert (rejected { check $content $wrong })
    let wrong = ($g | update metadata (($g.metadata | decode utf-8 | str replace 'tsubo@1.2.3' 'tsubo@9.0.0') | into binary))
    assert (rejected { check $content $wrong })
    let forged = ($content | update contents.0.checksum ('0' | fill -w 64 -c '0'))
    assert (rejected { check $forged $g })

    # Each retained external input must be rechecked, including an unused
    # third-party archive. Restore exact bytes between independent controls.
    for path in [$f.leaf $f.leaf_index ($f.fixture.registry | path join 'tsubo-1.2.3.crate') ($f.fixture.repo | path join 'Cargo.lock') $f.fixture.receipt] {
        let original = (open --raw $path | into binary)
        'tampered' | save --append --raw $path
        assert (rejected { check $content $g })
        $original | save --force --raw $path
    }
    assert equal (check $content $g) $checked
    assert (not ($f.fixture.output | path exists -n))
}

def 'test bound graph: mismatched embedded declaration fails after inventory' [] {
    # The archive has a declared dependency while its row and lock have none.
    # Inventory alone permits this, but the outer content gate must reject it.
    let f = (fixture true)
    assert equal $f.inventory.outcome 'inventory-only'
    assert (rejected { verify-archive-contents $f.inventory })
}

def main [] { run-tests }

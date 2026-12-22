#!/usr/bin/env nu
# Pure synthetic graph fixtures; no Cargo, network, registry or subprocesses.
use std/assert
use runner.nu *
use ../project.nu [PUBLISH]
use ../registry/prefix_graph.nu [check-prefix-graph]
const REGISTRY = 'registry+https://github.com/rust-lang/crates.io-index'

def rejected [body: closure] { try { do $body | ignore; false } catch { true } }

def fixture [ordinal: int] {
    let prefix = ($PUBLISH | first $ordinal)
    let version = '1.2.3'
    let consumer = '/fixture/consumer'
    let home = '/fixture/home'
    let rootid = $'path+file://($consumer)#candidate-consumer@0.0.0'
    let digest = ('a' | fill -w 64 -c 'a')
    let allowed = ($prefix | each {|name| {name: $name, version: $version, checksum: $digest} })
    let deps = ($prefix | each {|name| {name: $name, source: $REGISTRY, req: '=1.2.3', kind: null, rename: null, target: null, registry: null, path: null, optional: false, uses_default_features: false, features: []} })
    let packages = ($prefix | each {|name| {name: $name, version: $version, id: $'($REGISTRY)#($name)@($version)', source: $REGISTRY, manifest_path: $'($home)/registry/src/local/($name)-($version)/Cargo.toml'} })
    let ids = ($packages | each {|p| $p.id })
    let direct = ($prefix | each {|name| {name: ($name | str replace --all '-' '_'), pkg: $'($REGISTRY)#($name)@($version)', dep_kinds: [{kind: null, target: null}]} })
    let nodes = ($packages | each {|p| {id: $p.id, dependencies: [], deps: [], features: []} })
    let root = {name: 'candidate-consumer', version: '0.0.0', id: $rootid, source: null, manifest_path: $'($consumer)/Cargo.toml', dependencies: $deps}
    let rootnode = {id: $rootid, dependencies: $ids, deps: $direct, features: []}
    let metadata = {workspace_root: $consumer, workspace_members: [$rootid], packages: ([$root] | append $packages), resolve: {root: $rootid, nodes: ([$rootnode] | append $nodes)}}
    let lockdeps = ($prefix | each {|name| $'"($name)"' } | str join ', ')
    let crate_rows = ($prefix | each {|name| $'[[package]]
name = "($name)"
version = "($version)"
source = "($REGISTRY)"
checksum = "($digest)"
' } | str join (char nl))
    let lock = $'version = 4
[[package]]
name = "candidate-consumer"
version = "0.0.0"
dependencies = [($lockdeps)]
($crate_rows)'
    {ordinal: $ordinal, version: $version, consumer: $consumer, home: $home, allowed: $allowed, metadata: $metadata, lock: $lock}
}

def check [f: record] {
    check-prefix-graph $f.ordinal $f.version $f.allowed ($f.lock | into binary) ($f.metadata | to json --raw | into binary) $f.consumer $f.home
}

def 'test prefix graph: every cumulative prefix has only untrusted consistency outcome' [] {
    for ordinal in 1..21 {
        let f = (fixture $ordinal)
        let got = (check $f)
        assert equal $got.outcome 'self-reported-graph-consistency-only'
        assert equal $got.crates ($PUBLISH | first $ordinal)
    }
}

def 'test prefix graph: third party transitive edge must agree across lock and metadata' [] {
    mut f = (fixture 2)
    let digest = ('b' | fill -w 64 -c 'b')
    let leafid = $'($REGISTRY)#leaf@2.0.0'
    let leaf = {name: 'leaf', version: '2.0.0', id: $leafid, source: $REGISTRY, manifest_path: $'($f.home)/registry/src/local/leaf-2.0.0/Cargo.toml'}
    let leafnode = {id: $leafid, dependencies: [], deps: [], features: []}
    let edge = {name: 'leaf_alias', pkg: $leafid, dep_kinds: [{kind: null, target: null}]}
    $f = ($f | update allowed ($f.allowed | append {name: 'leaf', version: '2.0.0', checksum: $digest}))
    $f = ($f | update metadata.packages ($f.metadata.packages | append $leaf))
    $f = ($f | update metadata.resolve.nodes ($f.metadata.resolve.nodes | append $leafnode))
    $f = ($f | update metadata.resolve.nodes.1.dependencies [$leafid] | update metadata.resolve.nodes.1.deps [$edge])
    let needle = $'name = "tsubo"
version = "1.2.3"
source = "($REGISTRY)"
'
    assert ($f.lock | str contains $needle)
    let changed = ($f.lock | str replace $needle $'($needle)dependencies = ["leaf"]
')
    let leaflock = $'
[[package]]
name = "leaf"
version = "2.0.0"
source = "($REGISTRY)"
checksum = "($digest)"
'
    $f = ($f | update lock $'($changed)($leaflock)')
    assert equal (check $f).outcome 'self-reported-graph-consistency-only'
    let bad = ($f | update metadata.resolve.nodes.1.deps [])
    assert (rejected { check $bad })
    let bad = ($f | update lock ($f.lock | str replace 'dependencies = ["leaf"]' 'dependencies = ["missing"]'))
    assert (rejected { check $bad })
}

def 'test prefix graph: wrong pins source checksum path and lock fields fail' [] {
    let f = (fixture 2)
    let cases = [
        ($f | update lock ($f.lock | str replace $REGISTRY 'git+https://example.invalid'))
        ($f | update lock ($f.lock | str replace 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa' 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb'))
        ($f | update lock ($f.lock | str replace 'version = "1.2.3"' 'version = "1.2.4"'))
        ($f | update lock $"($f.lock)\nreplace = 'other'")
        ($f | update metadata.packages.1.manifest_path '/wrong/Cargo.toml')
        ($f | update metadata.packages.0.dependencies.0.req '^1.2.3')
        ($f | update metadata.packages.0.dependencies.0.uses_default_features true)
        ($f | update metadata.packages.0.dependencies.0.path '/tmp/override')
        ($f | update metadata.packages.0.source $REGISTRY)
        ($f | update ordinal 1)
    ]
    for bad in $cases { assert (rejected { check $bad }) }
}

def 'test prefix graph: fabricated graph and duplicate JSON fail' [] {
    let f = (fixture 2)
    let bad_node = ($f | update metadata.resolve.nodes.1.dependencies [$'($REGISTRY)#fusuma-render@1.2.3'])
    assert (rejected { check $bad_node })
    let bad_edge = ($f | update metadata.resolve.nodes.0.deps.0.pkg $'($REGISTRY)#missing@1.2.3')
    assert (rejected { check $bad_edge })
    let bad_kind = ($f | update metadata.resolve.nodes.0.deps.0.dep_kinds.0.kind 'build')
    assert (rejected { check $bad_kind })
    let bad_feature = ($f | update metadata.resolve.nodes.0.features ['unexpected'])
    assert (rejected { check $bad_feature })
    let missing = ($f | update metadata.resolve.nodes ($f.metadata.resolve.nodes | drop))
    assert (rejected { check $missing })
    assert (rejected { check-prefix-graph 2 $f.version $f.allowed ($f.lock | into binary) ('{"a":1,"a":2}' | into binary) $f.consumer $f.home })
    assert (rejected { check-prefix-graph 2 $f.version $f.allowed ($f.lock | into binary) ($f.metadata | to json --raw | into binary) '/fixture/home/subdir' $f.home })
}

def main [] { run-tests }

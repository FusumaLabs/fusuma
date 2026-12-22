#!/usr/bin/env nu
# Pure all-prefix lock/metadata consistency plus an opt-in content-gate binding.
# This module does not execute Cargo, stage a registry or prove offline execution.
use receipt.nu [strict-json]
use archive_contents.nu [recheck-archive-contents]
use ../project.nu [PUBLISH]
const REGISTRY = 'registry+https://github.com/rust-lang/crates.io-index'

def list-like [value: any] {
    let t = ($value | describe)
    ($t | str starts-with 'list<') or ($t | str starts-with 'table<')
}

def safe-path [value: string] {
    if not ($value =~ '^/([A-Za-z0-9._-]+/)*[A-Za-z0-9._-]+$') or (($value | path split) | any {|p| $p in ['.' '..'] }) { error make {msg: 'unsafe expected path'} }
}

def ref-id [reference: string, packages: list] {
    if not ($reference =~ '^[A-Za-z0-9_-]+( [0-9][0-9A-Za-z.+-]*)?$') { error make {msg: 'unsupported lock dependency reference'} }
    let parts = ($reference | split row ' ')
    let matches = ($packages | where {|p| $p.name == $parts.0 and (($parts | length) == 1 or $p.version == $parts.1) })
    if ($matches | length) != 1 { error make {msg: 'ambiguous or absent lock dependency'} }
    $matches.0.id
}

# This pure helper accepts caller-supplied policies and bytes; successful
# consistency is not evidence that Cargo was executed or that inputs are trusted.
export def check-prefix-graph [ordinal: int, version: string, allowed: list, lock_bytes: binary, metadata_bytes: binary, consumer: string, cargo_home: string] {
    if $ordinal < 1 or $ordinal > ($PUBLISH | length) or not ($version =~ '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?$') { error make {msg: 'invalid prefix or candidate version'} }
    safe-path $consumer
    safe-path $cargo_home
    if $consumer == $cargo_home or ($consumer | str starts-with $'($cargo_home)/') or ($cargo_home | str starts-with $'($consumer)/') { error make {msg: 'consumer and cargo home overlap'} }
    if ($lock_bytes | bytes length) > 8388608 or ($metadata_bytes | bytes length) > 33554432 { error make {msg: 'oversized graph evidence'} }
    let prefix = ($PUBLISH | first $ordinal)
    mut identities = []
    for p in $allowed {
        if (($p | columns | sort) != ['checksum' 'name' 'version']) or ($p.name | describe) != 'string' or not ($p.name =~ '^[A-Za-z0-9_-]+$') or ($p.version | describe) != 'string' or not ($p.version =~ '^[0-9][0-9A-Za-z.+-]*$') or ($p.checksum | describe) != 'string' or not ($p.checksum =~ '^[0-9a-f]{64}$') { error make {msg: 'invalid allowed package identity'} }
        let key = $'($p.name)@($p.version)'
        if $key in $identities { error make {msg: 'duplicate allowed package identity'} }
        $identities = ($identities | append $key)
        if ($p.name | str lowercase) in $PUBLISH and ($p.name not-in $prefix or $p.version != $version) { error make {msg: 'unexpected candidate in allowed set'} }
    }
    for name in $prefix {
        if ($allowed | where {|p| $p.name == $name and $p.version == $version } | length) != 1 { error make {msg: 'missing allowed candidate'} }
    }
    let lock_text = ($lock_bytes | decode utf-8)
    if ($lock_text | into binary) != $lock_bytes { error make {msg: 'invalid lock UTF-8'} }
    let lock = ($lock_text | from toml)
    if ($lock | get -o version) != 4 or (($lock | columns | sort) != ['package' 'version']) or not (list-like ($lock | get -o package)) { error make {msg: 'unsupported lockfile'} }
    let metadata = (strict-json $metadata_bytes).value
    if not (list-like ($metadata | get -o packages)) or not (list-like ($metadata | get -o resolve.nodes)) { error make {msg: 'metadata package or node list missing'} }
    let rootid = ($metadata | get -o resolve.root)
    if $rootid != $'path+file://($consumer)#candidate-consumer@0.0.0' or ($metadata | get -o workspace_root) != $consumer or ($metadata | get -o workspace_members) != [$rootid] { error make {msg: 'metadata root or workspace mismatch'} }
    let roots = ($metadata.packages | where id == $rootid)
    if ($roots | length) != 1 { error make {msg: 'metadata root package missing or duplicated'} }
    let root = $roots.0
    if ($root | get -o name) != 'candidate-consumer' or ($root | get -o version) != '0.0.0' or ($root | get -o source) != null or ($root | get -o manifest_path) != $'($consumer)/Cargo.toml' { error make {msg: 'metadata root package mismatch'} }
    let locked_root = ($lock.package | where {|p| $p.name == 'candidate-consumer' and $p.version == '0.0.0' and ($p | get -o source) == null })
    if ($locked_root | length) != 1 or ($locked_root.0 | get -o checksum) != null { error make {msg: 'lock root missing or duplicated'} }
    mut packages = [{name: 'candidate-consumer', version: '0.0.0', id: $rootid}]
    for p in $lock.package {
        if ($p | columns | any {|column| $column not-in ['name' 'version' 'source' 'checksum' 'dependencies'] }) { error make {msg: 'unsupported lock package field'} }
        if $p == $locked_root.0 { continue }
        let name = ($p | get -o name)
        let ver = ($p | get -o version)
        let checksum = ($p | get -o checksum)
        if ($p | get -o source) != $REGISTRY or ($allowed | where {|a| $a.name == $name and $a.version == $ver and $a.checksum == $checksum } | length) != 1 { error make {msg: 'lock package is not in verified registry inventory'} }
        let matching = ($metadata.packages | where {|m| ($m | get -o name) == $name and ($m | get -o version) == $ver and ($m | get -o source) == $REGISTRY })
        if ($matching | length) != 1 { error make {msg: 'registry metadata package missing or duplicated'} }
        let m = $matching.0
        let id = $'($REGISTRY)#($name)@($ver)'
        if ($m | get -o id) != $id { error make {msg: 'registry metadata package ID mismatch'} }
        let path = ($m | get -o manifest_path)
        let base = $'($cargo_home)/registry/src/'
        if ($path | describe) != 'string' or not ($path | str starts-with $base) { error make {msg: 'registry metadata manifest is outside Cargo home'} }
        let suffix = ($path | str substring ($base | str length).. | split row '/')
        if ($suffix | length) != 3 or not ($suffix.0 =~ '^[A-Za-z0-9_-]+$') or $suffix.1 != $'($name)-($ver)' or $suffix.2 != 'Cargo.toml' { error make {msg: 'invalid registry manifest path'} }
        $packages = ($packages | append {name: $name, version: $ver, id: $id})
    }
    let ids = ($packages | get id)
    if ($ids | uniq | length) != ($ids | length) or ($metadata.packages | length) != ($ids | length) { error make {msg: 'duplicate or extra package'} }
    for name in $PUBLISH {
        let selected = ($packages | where name == $name)
        if $name in $prefix {
            if ($selected | length) != 1 or $selected.0.version != $version { error make {msg: 'prefix candidate missing or not pinned'} }
        } else if not ($selected | is-empty) { error make {msg: 'future candidate selected'} }
    }
    let direct = ($root | get -o dependencies)
    if not (list-like $direct) or ($direct | length) != ($prefix | length) { error make {msg: 'root dependency count mismatch'} }
    for name in $prefix {
        let matches = ($direct | where {|d| ($d | get -o name) == $name })
        if ($matches | length) != 1 { error make {msg: 'root dependency missing or duplicated'} }
        let d = $matches.0
        if ($d | get -o source) != $REGISTRY or ($d | get -o req) != $'=($version)' or ($d | get -o kind) != null or ($d | get -o rename) != null or ($d | get -o target) != null or ($d | get -o registry) != null or ($d | get -o path) != null or ($d | get -o optional) != false or ($d | get -o uses_default_features) != false or ($d | get -o features) != [] { error make {msg: 'root dependency is not exact registry-only pin'} }
    }
    let nodes = $metadata.resolve.nodes
    if ($nodes | length) != ($ids | length) { error make {msg: 'metadata node count mismatch'} }
    let graph_packages = $packages
    for p in $graph_packages {
        let lp = ($lock.package | where {|l| $l.name == $p.name and $l.version == $p.version })
        let ns = ($nodes | where id == $p.id)
        if ($lp | length) != 1 or ($ns | length) != 1 { error make {msg: 'missing or duplicated lock package or metadata node'} }
        let raw = ($lp.0 | get -o dependencies)
        let refs = if $raw == null { [] } else { $raw }
        if not (list-like $refs) or ($refs | any {|r| ($r | describe) != 'string' }) or ($refs | uniq | length) != ($refs | length) { error make {msg: 'invalid lock dependency references'} }
        let expected = ($refs | each {|r| ref-id $r $graph_packages } | sort)
        let n = $ns.0
        let node_deps = ($n | get -o dependencies)
        let edges = ($n | get -o deps)
        let features = ($n | get -o features)
        if not (list-like $node_deps) or not (list-like $edges) or not (list-like $features) or ($features | any {|f| ($f | describe) != 'string' }) or ($features | uniq | length) != ($features | length) or ($node_deps | sort) != $expected { error make {msg: 'lock and metadata node graph differ'} }
        for edge in $edges {
            let kinds = ($edge | get -o dep_kinds)
            if ($edge | get -o name | describe) != 'string' or ($edge | get -o pkg) not-in $ids or not (list-like $kinds) or ($kinds | is-empty) or ($kinds | any {|k| ($k | get -o kind) not-in [null 'dev' 'build'] or (($k | get -o target) != null and ($k.target | describe) != 'string') }) { error make {msg: 'invalid resolved metadata edge'} }
        }
        if (($edges | each {|edge| $edge.pkg } | uniq | sort) != ($node_deps | uniq | sort)) { error make {msg: 'metadata edge and dependency IDs differ'} }
    }
    let rootnode = ($nodes | where id == $rootid | first)
    let expected_root_ids = ($prefix | each {|name| $'($REGISTRY)#($name)@($version)' } | sort)
    if ($rootnode.dependencies | sort) != $expected_root_ids or ($rootnode | get -o features) != [] or ($rootnode.deps | length) != ($prefix | length) { error make {msg: 'resolved root edges do not match exact prefix'} }
    for name in $prefix {
        let id = $'($REGISTRY)#($name)@($version)'
        let edges = ($rootnode.deps | where {|edge| $edge.pkg == $id })
        let crate_name = ($name | str replace --all '-' '_')
        if ($edges | length) != 1 or ($edges.0 | get -o name) != $crate_name or ($edges.0 | get -o dep_kinds) != [{kind: null, target: null}] { error make {msg: 'invalid direct resolved edge'} }
    }
    {outcome: 'self-reported-graph-consistency-only', ordinal: $ordinal, crates: $prefix, lock_sha256: ($lock_bytes | hash sha256), metadata_sha256: ($metadata_bytes | hash sha256)}
}

# Revalidates candidate archives, source, approval, index and third-party
# inventory through the opt-in content gate; does not validate process claims.
export def check-bound-prefix-graph [content: record, ordinal: int, lock_bytes: binary, metadata_bytes: binary, consumer: string, cargo_home: string] {
    recheck-archive-contents $content | ignore
    let inventory = $content.inventory
    let manifest = $inventory.index.archives.manifest.value
    let prefix = ($PUBLISH | first $ordinal)
    let candidates = ($prefix | each {|name| {name: $name, version: $manifest.version, checksum: ($manifest.packages | get $name)} })
    let third = ($inventory.inventory | each {|p| {name: $p.name, version: $p.version, checksum: $p.checksum} })
    let checked = (check-prefix-graph $ordinal $manifest.version ($candidates | append $third) $lock_bytes $metadata_bytes $consumer $cargo_home)
    recheck-archive-contents $content | ignore
    $checked
}

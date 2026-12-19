#!/usr/bin/env nu
# ── Fusuma · test_project.nu ──────────────────────────────────────
# scripts/project.nu must match the workspace: a stale list breaks a release.

use std/assert
use runner.nu *
use ../project.nu [BINS PUBLISH]

def packages [] {
    let root = ($env.CURRENT_FILE | path dirname | path join ".." "..")
    do { cd $root; ^cargo metadata --locked --no-deps --offline --format-version 1 } | from json | get packages
}

# Cargo strips path-only dev dependencies from packages, but retains those with a version, including `version = "*"`.
# Metadata's `req = "*"` alone cannot distinguish the two; resolve workspace-inherited specifications as well.
def versioned [spec: any, workspace: record, alias: string]: nothing -> bool {
    let resolved = if (($spec | describe) | str starts-with "record") and ($spec | get -o workspace | default false) {
        $workspace | get -o $alias
    } else { $spec }
    if $resolved == null { error make {msg: $"missing workspace dependency ($alias)"} }
    if ($resolved | describe) == "string" { return true }
    ($resolved | get -o version) != null
}

def packaged_dependency [dep: record, manifest: record, workspace: record]: nothing -> bool {
    if $dep.path? == null { return false }
    if $dep.kind? != "dev" { return true }
    let alias = $dep.rename? | default $dep.name
    let target = $dep.target? | default ""
    let tables = if ($target | is-empty) { $manifest } else { $manifest | get -o target | default {} | get -o $target | default {} }
    let spec = $tables | get -o dev-dependencies | default {} | get -o $alias
    if $spec == null { error make {msg: $"missing dev dependency ($alias) in manifest"} }
    versioned $spec $workspace $alias
}

# Report local dependencies that are absent from, or not earlier in, a proposed release order.
def order_problems [pkgs: list, order: list<string>]: nothing -> list<record> {
    let root = $env.CURRENT_FILE | path dirname | path join ".." ".."
    let ws = open ($root | path join Cargo.toml) | get workspace.dependencies
    mut bad = []
    for i in 0..<($order | length) {
        let name = $order | get $i
        let p = $pkgs | where name == $name | first
        let manifest = open $p.manifest_path
        for dep in $p.dependencies {
            if not (packaged_dependency $dep $manifest $ws) { continue }
            let at = $order | enumerate | where item == $dep.name | get -o index.0
            if $at == null or $at >= $i {
                $bad = ($bad | append {from: $name, to: $dep.name})
            }
        }
    }
    $bad | uniq
}

def "test regression_project: vector cannot precede its versioned sumie dev dependency" [] {
    let pkgs = packages
    assert equal (order_problems $pkgs $PUBLISH) []
    let old = $PUBLISH | each {|name| if $name == "sumie" { "fusuma-vector" } else if $name == "fusuma-vector" { "sumie" } else { $name } }
    assert equal (order_problems $pkgs $old) [{from: fusuma-vector, to: sumie}]
    let missing = $PUBLISH | where {|name| $name != "sumie" }
    assert ({from: fusuma-vector, to: sumie} in (order_problems $pkgs $missing))
    let self_edge = ($pkgs | where name == sumie | first | upsert dependencies [{name: sumie, path: ".", kind: null}])
    assert equal (order_problems [$self_edge] [sumie]) [{from: sumie, to: sumie}]
}

def "test project: release entries are unique" [] {
    assert equal ($PUBLISH | uniq | length) ($PUBLISH | length)
}

def "test project: packaged dev edges distinguish path only from a version" [] {
    let ws = {alias: {path: "../sumie", version: "*"}, pathonly: {path: "../oracle"}}
    let manifest = {dev-dependencies: {alias: {workspace: true}, pathonly: {workspace: true}, direct: {path: "../direct", version: "*"}}, target: {"cfg(unix)": {dev-dependencies: {local: {path: "../local", version: "0.3"}}}}}
    let dep = {name: sumie, rename: alias, kind: dev, path: "../sumie", target: null}
    assert (packaged_dependency $dep $manifest $ws)
    assert not (packaged_dependency ($dep | merge {name: pathonly, rename: null}) $manifest $ws)
    assert (packaged_dependency ($dep | merge {name: direct, rename: null}) $manifest $ws)
    assert (packaged_dependency ($dep | merge {name: local, rename: null, target: "cfg(unix)"}) $manifest $ws)
    assert (packaged_dependency ($dep | merge {kind: null}) $manifest $ws)
    assert not (packaged_dependency ($dep | merge {path: null}) $manifest $ws)
    assert (versioned "*" {} "direct")
    assert not (versioned {path: "../x"} {} "direct")
    assert equal (try { versioned {workspace: true} {} "missing"; "no error" } catch {|e| $e.msg }) "missing workspace dependency missing"
    assert equal (try { packaged_dependency ($dep | merge {name: missing, rename: null}) $manifest $ws; "no error" } catch {|e| $e.msg }) "missing dev dependency missing in manifest"
}

def "test regression_project: embedded is cargo eligible but deliberately not in the release list" [] {
    let embedded = packages | where name == fusuma-platform-embedded | first
    assert ($embedded.publish == null) "Cargo does not set publish = false for embedded"
    assert ("fusuma-platform-embedded" not-in $PUBLISH) "the release policy excludes embedded"
}

def "test project: every binary is a bin target of its crate" [] {
    let pkgs = packages
    for b in $BINS {
        let p = $pkgs | where name == $b.crate
        assert equal ($p | length) 1 $"($b.crate) is a workspace package"
        let bins = $p.0.targets | where {|t| "bin" in $t.kind } | get name
        assert ($b.bin in $bins) $"($b.crate) builds the binary ($b.bin)"
    }
}

def "test project: every published crate is publishable and listed after its path dependencies" [] {
    let pkgs = packages
    for i in 0..<($PUBLISH | length) {
        let c = $PUBLISH | get $i
        let p = $pkgs | where name == $c
        assert equal ($p | length) 1 $"($c) is a workspace package"
        assert ($p.0.publish != []) $"($c) is not publish = false"
    }
    assert equal (order_problems $pkgs $PUBLISH) [] "local packaged dependencies precede their consumers"
}

def "test project: the readme of every published crate exists" [] {
    let pkgs = packages
    for c in $PUBLISH {
        let p = $pkgs | where name == $c | first
        if $p.readme? != null {
            let path = $p.manifest_path | path dirname | path join $p.readme
            assert ($path | path exists) $"($c): readme ($p.readme) exists, or cargo publish fails"
        }
    }
}

def main [] { run-tests }

#!/usr/bin/env nu
# ── Fusuma · test_layers.nu ───────────────────────────────────────────────

use std/assert
use runner.nu *
use ../ci/layers.nu [violations resolved_packages is_renderer is_toolkit platform_violations is_platform_source feature_violations build_violations parse_tree]

def pkg [name: string, deps: list<string>]: nothing -> record {
    { name: $name, dependencies: ($deps | each { |d| { name: $d } }) }
}

def "test regression_layers: isolated feature trees reject unexpected linked dependencies" [] {
    let rows = parse_tree "0fusuma v1\n1helper v1\n2wgpu v1\n1parley v1\n"
    assert equal (feature_violations bare $rows | get path) [[fusuma helper wgpu] [fusuma parley]]
    assert equal (feature_violations sumie $rows | get path) [[fusuma helper wgpu] [fusuma parley]]
    assert equal (feature_violations text (parse_tree "0fusuma v1\n1sumie v1" ) | get path) [[fusuma sumie]]
    assert equal (feature_violations gpu (parse_tree "0fusuma v1\n1wgpu v1\n1parley v1\n1taffy v1\n1vello-oracle v1") | get path) [[fusuma taffy] [fusuma vello-oracle]]
    assert equal (feature_violations defaults (parse_tree "0fusuma v1\n1parley v1")) []
}

def "test regression_layers: build-only oracle is rejected without treating wgpu as linked" [] {
    let normal = parse_tree "0fusuma v1\n1parley v1"
    let builds = parse_tree "0fusuma v1\n1parley v1\n1tool v1\n2taffy v1\n2wgpu v1\n2vello-oracle v1"
    assert equal (build_violations $normal $builds | get path) [[fusuma tool taffy] [fusuma tool vello-oracle]]
}

def "test layers: crates are told apart by name" [] {
    assert (is_renderer "fusuma-render")
    assert (is_renderer "sumie")
    assert (not (is_renderer "fusuma-renderer-ui"))
    assert (not (is_renderer "fusuma-render-new"))
    assert (not (is_renderer "fusuma"))
    assert (is_toolkit "fusuma")
    assert (is_toolkit "fusuma")
    assert (is_toolkit "fusuma-renderer-ui")
    assert (not (is_toolkit "sumie"))
    assert (not (is_toolkit "skrifa"))
}

def "test layers: a renderer crate that depends on the toolkit is reported" [] {
    let bad = violations [(pkg sumie [skrifa fusuma]) (pkg fusuma-render [])]
    assert equal $bad [{ from: sumie, to: fusuma, path: [sumie fusuma], kinds: [normal] }]
}

def "test regression_layers: transitive drawing support cannot bring in the toolkit" [] {
    let graph = [(pkg sumie [fusuma-text]) (pkg fusuma-text [fusuma-ui]) (pkg fusuma-ui [])]
    let bad = violations $graph
    assert equal $bad [{from: sumie, to: fusuma-ui, path: [sumie fusuma-text fusuma-ui], kinds: [normal normal]}]
}

def "test regression_layers: oracle, unknown members, dev, build, rename and cycles" [] {
    let dep = {|name, kind| {name: $name, kind: $kind, rename: null, target: null, optional: false} }
    let support = {name: fusuma-text, dependencies: [(do $dep helper build)]}
    let renamed = (do $dep fusuma-ui null | upsert rename alias | upsert target "cfg(unix)" | upsert optional true)
    let helper = {name: helper, dependencies: [$renamed (do $dep fusuma-text null)]}
    # An unclassified workspace crate is itself forbidden, even before a path reaches its toolkit dependency.
    let bad = violations [{name: sumie, dependencies: [(do $dep fusuma-text null)]}, $support, $helper, (pkg fusuma-ui [])]
    assert equal $bad [{from: sumie, to: helper, path: [sumie fusuma-text helper], kinds: [normal build]}]
    let allowed_support = {name: fusuma-text, dependencies: [$renamed (do $dep sumie null)]}
    let bad = violations [{name: sumie, dependencies: [(do $dep fusuma-text null)]}, $allowed_support, (pkg fusuma-ui [])]
    assert equal $bad [{from: sumie, to: fusuma-ui, path: [sumie fusuma-text fusuma-ui], kinds: [normal normal]}]
    assert equal (violations [{name: sumie, dependencies: [(do $dep vello-oracle dev)]}, (pkg vello-oracle [])]) []
    let bad = violations [{name: sumie, dependencies: [(do $dep vello-oracle build)]}, (pkg vello-oracle [])]
    assert equal $bad [{from: sumie, to: vello-oracle, path: [sumie vello-oracle], kinds: [build]}]
    let external = {name: vello-oracle, member: false, dependencies: []}
    assert equal (violations [{name: sumie, dependencies: [(do $dep vello-oracle null)]}, $external]) [{from: sumie, to: vello-oracle, path: [sumie vello-oracle], kinds: [normal]}]
}

def "test regression_layers: resolved identities follow renamed external dependencies" [] {
    let meta = {
        workspace_members: [sumie-id ui-id]
        packages: [{id: sumie-id, name: sumie} {id: one, name: helper} {id: two, name: helper} {id: ui-id, name: fusuma-ui}]
        resolve: {nodes: [
            {id: sumie-id, deps: [{name: alias, pkg: two, dep_kinds: [{kind: null, target: "cfg(unix)"}]}]}
            {id: one, deps: []}
            {id: two, deps: [{name: renamed-ui, pkg: ui-id, dep_kinds: [{kind: build, target: null}]}]}
            {id: ui-id, deps: []}
        ]}
    }
    let bad = violations (resolved_packages $meta)
    assert equal $bad [{from: sumie, to: fusuma-ui, path: [sumie helper fusuma-ui], kinds: [normal build]}]
}

def "test regression_layers: a shared support node is visited once" [] {
    let graph = [(pkg sumie [fusuma-text fusuma-fonts]) (pkg fusuma-text [tsubo]) (pkg fusuma-fonts [tsubo]) (pkg tsubo [fusuma-ui]) (pkg fusuma-ui [])]
    assert equal (violations $graph) [{from: sumie, to: fusuma-ui, path: [sumie fusuma-text tsubo fusuma-ui], kinds: [normal normal normal]}]
    let diamond = [(pkg sumie [fusuma-text fusuma-fonts]) (pkg fusuma-text [fusuma-ui]) (pkg fusuma-fonts [fusuma-ui]) (pkg fusuma-ui [])]
    assert equal (violations $diamond) [{from: sumie, to: fusuma-ui, path: [sumie fusuma-text fusuma-ui], kinds: [normal normal]}]
}

def "test regression_layers: shortest path wins even with a cycle" [] {
    let graph = [(pkg sumie [fusuma-text fusuma-fonts]) (pkg fusuma-text [fusuma-fonts]) (pkg fusuma-fonts [sumie fusuma-ui]) (pkg fusuma-ui [])]
    assert equal (violations $graph) [{from: sumie, to: fusuma-ui, path: [sumie fusuma-fonts fusuma-ui], kinds: [normal normal]}]
}

def "test layers: renderer crates may depend on each other, and the toolkit on the renderer" [] {
    assert equal (violations [(pkg sumie [fusuma-render fusuma-text])]) []
    assert equal (violations [(pkg fusuma [fusuma-render sumie]) (pkg fusuma-widgets [fusuma])]) []
}

def "test layers: text and font crates are drawing support, which a renderer may use" [] {
    assert (not (is_toolkit "fusuma-text"))
    assert (not (is_toolkit "fusuma-fonts"))
    assert (not (is_toolkit "fusuma-icons"))
    assert (not (is_toolkit "fusuma-atlas"))
    assert (is_toolkit "fusuma-ui")
    assert equal (violations [(pkg sumie [fusuma-render fusuma-text fusuma-fonts])]) []
    assert equal (violations [(pkg sumie [fusuma-text fusuma-ui])] | length) 1
}

def "test layers: unrelated crates and empty lists are fine" [] {
    assert equal (violations []) []
    assert equal (violations [(pkg something [fusuma])]) []
    assert equal (violations [(pkg fusuma-render [])]) []
}

def "test layers: every offending dependency is listed" [] {
    let bad = violations [(pkg fusuma-render [fusuma-a fusuma-b]) (pkg sumie [fusuma-a])]
    assert equal ($bad | length) 3
}

def "test layers: this workspace follows the rule" [] {
    let metadata = cargo metadata --locked --format-version 1 --all-features | from json
    assert equal (violations (resolved_packages $metadata)) []
}

def "test layers: platform crates are told apart from the chooser" [] {
    assert (is_platform_source "crates/fusuma-platform-esp/src/lib.rs")
    assert (is_platform_source "/home/x/fusuma/crates/fusuma-platform-desktop/src/window.rs")
    assert (not (is_platform_source "crates/fusuma-platform/src/lib.rs"))
    assert (not (is_platform_source "crates/fusuma-ui/src/tree.rs"))
}

def "test layers: a platform crate that builds widgets or renders is reported" [] {
    let files = [
        { path: "crates/fusuma-platform-esp/src/a.rs", text: "let t: Tree<8> = make();" }
        { path: "crates/fusuma-platform-esp/src/d.rs", text: "let t = Tree::<8>::new();" }
        { path: "crates/fusuma-platform-esp/src/b.rs", text: "impl Renderer for Mine {}" }
        { path: "crates/fusuma-platform-desktop/src/c.rs", text: "let s = Style::new();\nButtonVariant::Primary" }
    ]
    let bad = platform_violations $files
    assert equal ($bad | length) 5
    assert equal ($bad | where file == "crates/fusuma-platform-esp/src/a.rs" | get pattern) ["Tree<"]
    assert equal ($bad | where file == "crates/fusuma-platform-esp/src/d.rs" | get pattern) ["Tree::<"]
}

def "test layers: comments, other crates and clean platform code are fine" [] {
    let files = [
        { path: "crates/fusuma-platform-esp/src/a.rs", text: "// a Tree<N> is built by the app\nlet shell = Shell::new(app);" }
        { path: "crates/fusuma-ui/src/tree.rs", text: "pub struct Tree<const N: usize>;" }
        { path: "crates/fusuma-platform/src/lib.rs", text: "Tree<" }
    ]
    assert equal (platform_violations $files) []
    assert equal (platform_violations []) []
}

def "test layers: no platform crate in this workspace defines components" [] {
    let sources = glob crates/fusuma-platform-*/src/**/*.rs | each { |p| { path: $p, text: (open --raw $p) } }
    assert (($sources | length) > 0)
    assert equal (platform_violations $sources) []
}

def main [] { run-tests }

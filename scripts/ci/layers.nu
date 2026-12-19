#!/usr/bin/env nu
# ──────────────────────────────────────────────────────────────────────────────
# Fusuma — Layer rule: the renderer never depends on the toolkit
# ──────────────────────────────────────────────────────────────────────────────
# Renderers (including sumie) must not reach toolkit, oracle or unclassified workspace crates through normal or
# build dependencies, even via drawing support. Dev dependencies are test-only. All optional and target-specific
# declarations count. Renderers may depend on each other and the explicit drawing-support crates below.
#
#   nu scripts/ci/layers.nu      # exit 1 and list the offending dependencies on a violation
# ──────────────────────────────────────────────────────────────────────────────

# Explicit identities: a new workspace crate must not become a renderer by its spelling alone.
export const RENDERERS = ["fusuma-render" "sumie"]
export def is_renderer [name: string]: nothing -> bool { $name in $RENDERERS }

# The crates below the renderers that know nothing of widgets: font data and text layout (a renderer measures and draws text
# with them) and the layout vocabulary (geometry such as `Rect`). A renderer may depend on them.
export const DRAWING_SUPPORT = ["fusuma-atlas" "fusuma-fonts" "fusuma-icons" "tsubo" "fusuma-text"]

# Whether `name` is a toolkit crate: a `fusuma` crate that is neither a renderer crate nor drawing support.
export def is_toolkit [name: string]: nothing -> bool {
    let ours = ($name == "fusuma") or ($name | str starts-with "fusuma-")
    $ours and (not (is_renderer $name)) and (not ($name in $DRAWING_SUPPORT))
}

# Resolve package IDs rather than dependency aliases or names: a registry may contain multiple versions.
# The all-feature resolve graph includes target-specific edges, including those for other platforms.
export def resolved_packages [metadata: record]: nothing -> list<record> {
    let members = $metadata.workspace_members
    let index = $metadata.packages | reduce -f {} {|p, acc| $acc | upsert $p.id {name: $p.name, member: ($p.id in $members)} }
    $metadata.resolve.nodes | each {|node|
        let owner = $index | get $node.id
        let deps = $node.deps | each {|d|
            let actual = $index | get $d.pkg
            $d.dep_kinds | each {|k| {id: $d.pkg, name: $actual.name, kind: $k.kind} }
        } | flatten
        {id: $node.id, name: $owner.name, member: $owner.member, dependencies: $deps}
    }
}

# Breadth-first production paths from each workspace renderer to forbidden packages. Normal and
# build dependencies count, including optional and target-specific edges; dev-only edges do not.
export def violations [packages: list]: nothing -> list<record> {
    let nodes = $packages | each {|p| $p | upsert id ($p.id? | default $p.name) | upsert member ($p.member? | default true) }
    mut bad = []
    for root in ($nodes | where {|p| $p.member and (is_renderer $p.name) }) {
        mut seen = [$root.id]
        mut queue = [{id: $root.id, path: [$root.name], kinds: []}]
        while not ($queue | is-empty) {
            let node = $queue | first
            $queue = ($queue | skip 1)
            let pkg = $nodes | where id == $node.id | first
            for dep in $pkg.dependencies {
                let id = $dep.id? | default $dep.name
                if $dep.kind? == "dev" or $id in $seen { continue }
                let child = $nodes | where id == $id | get -o 0
                let local = $child != null and $child.member
                let allowed = (is_renderer $dep.name) or ($dep.name in $DRAWING_SUPPORT)
                let forbidden = (is_toolkit $dep.name) or ($dep.name == "vello-oracle") or ($local and not $allowed)
                let path = $node.path | append $dep.name
                let kinds = $node.kinds | append ($dep.kind? | default "normal")
                if $forbidden {
                    $bad = ($bad | append {from: $root.name, to: $dep.name, path: $path, kinds: $kinds})
                    $seen = ($seen | append $id)
                } else if $child != null {
                    $seen = ($seen | append $id)
                    $queue = ($queue | append {id: $id, path: $path, kinds: $kinds})
                }
            }
        }
    }
    $bad
}

# What a platform crate must not contain: a component exists once, in the toolkit, and runs on every platform.
# A platform builds no widget tree and draws nothing itself; it brings up a screen and input and uses the
# shared shell.
export const PLATFORM_FORBIDDEN = [
    { pattern: "Tree<", why: "a platform builds no widget tree: the app does" }
    { pattern: "Tree::<", why: "a platform builds no widget tree: the app does" }
    { pattern: "Style::new", why: "a platform lays nothing out: the toolkit does" }
    { pattern: "TextRole::", why: "a platform draws no text of its own: the toolkit does" }
    { pattern: "ButtonVariant", why: "a platform defines no widgets: they live in fusuma-ui" }
    { pattern: "impl Renderer for", why: "a renderer is a fusuma-render-* crate, not part of a platform" }
    { pattern: "fn fill_rect(", why: "a platform draws no shapes: a renderer does" }
]

# Whether `path` is the source of a platform crate (`fusuma-platform-*`, not the chooser `fusuma-platform`).
export def is_platform_source [path: string]: nothing -> bool {
    $path =~ 'fusuma-platform-[^/]+/src/'
}

# `{file, pattern, why}` for each forbidden pattern in a platform crate's source. `files` is a list of
# `{path, text}`; comment lines are ignored.
export def platform_violations [files: list]: nothing -> list<record> {
    $files
    | where { |f| is_platform_source $f.path }
    | each { |f|
        let code = $f.text | lines | where { |l| not ($l | str trim | str starts-with "//") } | str join "\n"
        $PLATFORM_FORBIDDEN
        | where { |r| $code | str contains $r.pattern }
        | each { |r| { file: $f.path, pattern: $r.pattern, why: $r.why } }
    }
    | flatten
}

def main [] {
    let metadata = cargo metadata --locked --format-version 1 --all-features | from json
    let bad = violations (resolved_packages $metadata)
    let sources = glob crates/fusuma-platform-*/src/**/*.rs | each { |p| { path: $p, text: (open --raw $p) } }
    let dup = platform_violations $sources
    if ($bad | is-empty) and ($dup | is-empty) {
        print -e "layers ok: no renderer crate depends on a toolkit crate, and no platform crate defines components"
    } else {
        for v in $bad { print -e $"($v.path | str join ' -> ') \(($v.kinds | str join ', ')\): a renderer must not reach toolkit or unclassified workspace crates" }
        for v in $dup { print -e $"($v.file) contains '($v.pattern)': ($v.why)" }
        exit 1
    }
}

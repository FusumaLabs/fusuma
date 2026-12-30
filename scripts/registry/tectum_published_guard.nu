#!/usr/bin/env nu
# Pure snapshot consistency guard. It neither invokes Cargo nor proves registry publication.
use receipt.nu [strict-json]
use ../project.nu [PUBLISH]
const REGISTRY = 'registry+https://github.com/rust-lang/crates.io-index'

def list-like [x: any] {
    let t = ($x | describe)
    ($t | str starts-with 'list<') or ($t | str starts-with 'table<')
}

def text-toml [bytes: binary] {
    if ($bytes | bytes length) > 8388608 { error make {msg: 'oversized TOML'} }
    let s = ($bytes | decode utf-8)
    if ($s | into binary) != $bytes { error make {msg: 'invalid UTF-8'} }
    $s | from toml
}

# Only these two observed Tectum profile values are reviewed. Keep empty
# intermediate tables and unfamiliar keys fail-closed rather than treating
# an unrecognised shape as an effective no-op.
def config-table [value: any, keys: list] {
    if not (($value | describe) | str starts-with 'record<') { error make {msg: 'unsupported Cargo config shape'} }
    let actual = ($value | columns)
    if ($actual | is-empty) or ($actual | any {|key| $key not-in $keys }) { error make {msg: 'unsupported Cargo config key'} }
}

export def check-tectum-config [bytes: binary] {
    let config = (text-toml $bytes)
    if $config == {} { return }
    config-table $config ['profile']
    let profile = $config.profile
    config-table $profile ['dev']
    let dev = $profile.dev
    config-table $dev ['debug' 'package']
    if 'debug' in ($dev | columns) and (($dev.debug | describe) != 'string' or $dev.debug != 'line-tables-only') { error make {msg: 'unsupported dev debug setting'} }
    if 'package' in ($dev | columns) {
        let packages = $dev.package
        config-table $packages ['*']
        let wildcard = ($packages | get '*')
        config-table $wildcard ['debug']
        if (($wildcard.debug | describe) != 'bool') or $wildcard.debug != false { error make {msg: 'unsupported package debug setting'} }
    }
}

def fusuma-name [name: any] {
    if ($name | describe) != 'string' { return false }
    let canonical = ($name | str lowercase | str replace --all '_' '-')
    $canonical in $PUBLISH or ($canonical | str starts-with 'fusuma-') or $canonical == 'fusuma'
}

# `allowed` is an independently audited list of {name, version, checksum}, not
# inferred from the untrusted snapshot. `manifests` must include the root and
# every workspace member; `configs` are all effective Cargo config files in the
# audited invocation (including ancestors and CARGO_HOME). Caller must establish
# completeness and a clean environment; this helper does not inspect the host.
export def check-tectum-published [version: string, allowed: list, lock_bytes: binary, metadata_bytes: binary, manifests: list, configs: list] {
    if not ($version =~ '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-[0-9A-Za-z.-]+)?$') { error make {msg: 'invalid version'} }
    if ($metadata_bytes | bytes length) > 33554432 { error make {msg: 'oversized metadata'} }
    if ($allowed | is-empty) { error make {msg: 'empty approved inventory'} }
    for p in $allowed {
        if (($p | columns | sort) != ['checksum' 'name' 'version']) or $p.name not-in $PUBLISH or $p.version != $version or not ($p.checksum =~ '^[0-9a-f]{64}$') { error make {msg: 'invalid approved package'} }
    }
    let names = ($allowed | get name)
    if ($names | uniq | length) != ($names | length) or 'fusuma' not-in $names or 'fusuma-platform-desktop' not-in $names { error make {msg: 'missing or duplicate approved packages'} }
    let lock = (text-toml $lock_bytes)
    if ($lock | get -o version) != 4 or not (list-like ($lock | get -o package)) { error make {msg: 'unsupported lockfile'} }
    let meta = (strict-json $metadata_bytes).value
    if not (list-like ($meta | get -o packages)) or not (list-like ($meta | get -o workspace_members)) or not (list-like ($meta | get -o resolve.nodes)) { error make {msg: 'incomplete metadata'} }
    let root = ($meta | get -o workspace_root)
    if ($root | describe) != 'string' or not ($root | str starts-with '/') { error make {msg: 'unsupported workspace root'} }
    let members = $meta.workspace_members
    if ($members | is-empty) or ($members | uniq | length) != ($members | length) { error make {msg: 'invalid workspace members'} }
    mut required = [$'($root)/Cargo.toml']
    for id in $members {
        let matches = ($meta.packages | where {|p| ($p | get -o id) == $id })
        if ($matches | length) != 1 or ($matches.0 | get -o source) != null { error make {msg: 'bad workspace member'} }
        let path = ($matches.0 | get -o manifest_path)
        if ($path | describe) != 'string' or not ($path | str starts-with $'($root)/') or not ($path | str ends-with '/Cargo.toml') or '..' in ($path | split row '/') { error make {msg: 'bad member manifest path'} }
        if $path not-in $required { $required = ($required | append $path) }
    }
    let paths = ($manifests | get path)
    if ($paths | uniq | length) != ($paths | length) or ($paths | sort) != ($required | sort) { error make {msg: 'workspace manifest evidence incomplete'} }
    for entry in $manifests {
        let m = (text-toml $entry.bytes)
        if ($m | get -o patch) != null or ($m | get -o replace) != null { error make {msg: 'manifest patch or replace forbidden'} }
    }
    let configpaths = ($configs | get path)
    if ($configpaths | uniq | length) != ($configpaths | length) { error make {msg: 'duplicate configs'} }
    for entry in $configs {
        check-tectum-config $entry.bytes
    }
    let locked = ($lock.package | where {|p| fusuma-name ($p | get -o name) })
    let actual = ($meta.packages | where {|p| fusuma-name ($p | get -o name) })
    if ($locked | length) != ($allowed | length) or ($actual | length) != ($allowed | length) { error make {msg: 'Fusuma package inventory differs'} }
    mut ids = []
    for p in $allowed {
        let ls = ($locked | where {|x| ($x | get -o name) == $p.name })
        let ms = ($actual | where {|x| ($x | get -o name) == $p.name })
        if ($ls | length) != 1 or ($ms | length) != 1 { error make {msg: 'missing or duplicate package'} }
        let l = $ls.0
        let m = $ms.0
        let id = $'($REGISTRY)#($p.name)@($version)'
        if ($l | get -o version) != $version or ($l | get -o source) != $REGISTRY or ($l | get -o checksum) != $p.checksum or ($m | get -o version) != $version or ($m | get -o source) != $REGISTRY or ($m | get -o id) != $id { error make {msg: 'non-registry, wrong version or checksum'} }
        let path = ($m | get -o manifest_path)
        if ($path | describe) != 'string' or not ($path =~ $'/registry/src/[A-Za-z0-9_-]+/($p.name)-($version | str replace --all "." "\\.")/Cargo\.toml$') { error make {msg: 'unexpected registry manifest path'} }
        $ids = ($ids | append $id)
    }
    # Reject even unused workspace/registry package dependency declarations that
    # name a Fusuma crate with path/git/alternate source. Aliases use `name`.
    for pkg in $meta.packages {
        let deps = ($pkg | get -o dependencies)
        if not (list-like $deps) { error make {msg: 'metadata dependency declarations missing'} }
        for dep in $deps {
            if (fusuma-name ($dep | get -o name)) {
                if (['name' 'source' 'path' 'registry'] | any {|field| $field not-in ($dep | columns) }) or ($dep.source != $REGISTRY) or ($dep.path != null) or ($dep.registry != null) { error make {msg: 'Fusuma dependency declaration substituted or incomplete'} }
            }
        }
    }
    let target = ($meta.packages | where {|p| ($p | get -o name) == 'tectum-house-designer' and ($p | get -o id) in $members })
    if ($target | length) != 1 { error make {msg: 'missing Tectum consumer'} }
    let nodes = $meta.resolve.nodes
    let nodeids = ($nodes | get id)
    let packageids = ($meta.packages | get id)
    if ($nodeids | uniq | length) != ($nodeids | length) or ($packageids | uniq | length) != ($packageids | length) { error make {msg: 'duplicate package or resolution node'} }
    mut seen = []
    mut todo = [$target.0.id]
    while not ($todo | is-empty) {
        let id = ($todo | first)
        $todo = ($todo | skip 1)
        if $id in $seen { continue }
        let node = ($nodes | where {|n| ($n | get -o id) == $id })
        if ($node | length) != 1 or $id not-in $packageids or not (list-like ($node.0 | get -o dependencies)) { error make {msg: 'missing graph node or package'} }
        $seen = ($seen | append $id)
        $todo = ($todo | append $node.0.dependencies)
    }
    for name in ['fusuma' 'fusuma-platform-desktop'] {
        if $'($REGISTRY)#($name)@($version)' not-in $seen { error make {msg: 'consumer does not resolve required published crate'} }
    }
    {outcome: 'audited-snapshot-consistency-only', version: $version, lock_sha256: ($lock_bytes | hash sha256), metadata_sha256: ($metadata_bytes | hash sha256), packages: ($allowed | sort-by name), manifest_sha256: ($manifests | each {|e| {path: $e.path, sha256: ($e.bytes | hash sha256)} }), config_sha256: ($configs | each {|e| {path: $e.path, sha256: ($e.bytes | hash sha256)} })}
}

#!/usr/bin/env nu
# Synthetic tiny archives only; no Cargo, network or registry staging.
use std/assert
use runner.nu *
use ../registry/archive_contents.nu [compare-dependencies inspect-archive-content]

def rejected [body: closure] { try { do $body | ignore; false } catch { true } }

def example [] {
    let manifest = ('[package]
name = "demo"
version = "1.0.0"
[dependencies.renamed]
package = "leaf"
version = "^2"
optional = true
default-features = false
features = ["alloc"]
[target."cfg(unix)".build-dependencies.helper]
version = "1"
' | from toml)
    let deps = [
        {name: renamed, package: leaf, req: '^2', kind: normal, target: null, optional: true, default_features: false, features: [alloc], registry: null}
        {name: helper, package: null, req: '1', kind: build, target: 'cfg(unix)', optional: false, default_features: true, features: [], registry: null}
    ]
    {manifest: $manifest, deps: $deps}
}

def 'test archive contents: dependency metadata exact aliases kinds targets and flags' [] {
    let f = (example)
    compare-dependencies $f.manifest $f.deps
    assert (rejected { compare-dependencies $f.manifest ($f.deps | update 0.req '^3') })
    assert (rejected { compare-dependencies $f.manifest ($f.deps | update 0.package 'other') })
    assert (rejected { compare-dependencies $f.manifest ($f.deps | update 0.optional false) })
    assert (rejected { compare-dependencies $f.manifest ($f.deps | update 0.default_features true) })
    assert (rejected { compare-dependencies $f.manifest ($f.deps | update 0.features []) })
    assert (rejected { compare-dependencies $f.manifest ($f.deps | update 1.target null) })
    assert (rejected { compare-dependencies $f.manifest ($f.deps | update 1.kind 'dev') })
    assert (rejected { compare-dependencies $f.manifest ($f.deps | drop) })
    assert (rejected { compare-dependencies $f.manifest ($f.deps | append $f.deps.0) })
    assert (rejected { compare-dependencies ($f.manifest | upsert dependencies.renamed.path '../leaf') $f.deps })
    assert (rejected { compare-dependencies ($f.manifest | upsert dev_dependencies.hidden '1') $f.deps })
    assert (rejected { compare-dependencies $f.manifest ($f.deps | update 0.registry 'https://example.invalid') })
    assert (rejected { compare-dependencies $f.manifest ($f.deps | update 0.features null) })
}

def archive-fixture [mode: string] {
    let base = $'/tmp/sumie/registry-content-fixture-(random uuid)'
    let build = ($base | path join 'build')
    let root = ($build | path join 'demo-1.0.0')
    mkdir $root
    let file = ($root | path join 'Cargo.toml')
    let text = if $mode == 'wrong-name' { '[package]\nname = "evil"\nversion = "1.0.0"\n' } else { '[package]\nname = "demo"\nversion = "1.0.0"\n' }
    ($text | str replace --all '\n' (char nl)) | save --raw $file
    if $mode == 'symlink' { ^ln -s Cargo.toml ($root | path join 'link') }
    let archive = ($base | path join 'demo-1.0.0.crate')
    let args = if $mode == 'duplicate' { ['demo-1.0.0' 'demo-1.0.0'] } else { ['demo-1.0.0'] }
    let result = (do { ^tar -C $build -czf $archive ...$args } | complete)
    if $result.exit_code != 0 { error make {msg: 'fixture tar creation failed'} }
    {archive: $archive, checksum: (open --raw $archive | hash sha256)}
}

def 'test archive contents: tar manifest identity checksum duplicate and links' [] {
    let good = (archive-fixture 'good')
    let inspected = (inspect-archive-content $good.archive 'demo' '1.0.0' $good.checksum [])
    assert equal $inspected.name 'demo'
    assert (rejected { inspect-archive-content $good.archive 'demo' '1.0.0' ('0' | fill -w 64 -c '0') [] })
    assert (rejected { inspect-archive-content $good.archive 'demo' '1.0.0' $good.checksum (example).deps })
    for issue in ['wrong-name' 'symlink' 'duplicate'] {
        let f = (archive-fixture $issue)
        assert (rejected { inspect-archive-content $f.archive 'demo' '1.0.0' $f.checksum [] })
    }
}

def main [] { run-tests }

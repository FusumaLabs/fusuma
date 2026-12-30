#!/usr/bin/env nu
# Explicit opt-in: many repeated checks of tiny, entirely synthetic archives.
# This is not a real candidate rehearsal, a release bump, or a publication.
use std/assert
use runner.nu *
use ../project.nu [PUBLISH]
use ../registry/index_identity.nu [index-path verify-index]
use ../registry/third_party_adapter.nu [verify-third-party]
use ../registry/archive_contents.nu [verify-archive-contents]
use ../registry/offline_rehearsal.nu [rehearse bound-input-fingerprints]
use test_registry_archive.nu

def tool [name: string] {
    let result = (do { ^rustup which --toolchain 1.90 $name } | complete)
    if $result.exit_code != 0 { error make {msg: 'installed Rust 1.90 required'} }
    $result.stdout | str trim
}

# Every archive after the first depends on its predecessor. In the failure
# fixture the first instead depends on the next, absent from prefix one.
def fixture [first_future: bool] {
    let lock = 'version = 4
[[package]]
name = "fixture-source"
version = "0.5.0"
'
    let f = if $first_future {
        test_registry_archive fixture $lock --version '0.5.0' --chain --first-future
    } else {
        test_registry_archive fixture $lock --version '0.5.0' --chain
    }
    let archives = (test_registry_archive check $f)
    let index = ($f.registry | path join index)
    let third = ($f.root | path join third)
    mkdir $index $third
    '{"dl":"https://invalid.example"}' | save --raw ($index | path join config.json)
    for item in ($PUBLISH | enumerate) {
        let name = $item.item
        let dep = if $first_future and $item.index == 0 { $PUBLISH.1 } else if $item.index > 0 { $PUBLISH | get ($item.index - 1) } else { null }
        let deps = if $dep == null { [] } else { [{name: $dep, req: '=0.5.0', features: [], optional: false, default_features: false, target: null, kind: 'normal', registry: null}] }
        let path = ($index | path join (index-path $name))
        mkdir ($path | path dirname)
        {name: $name, vers: '0.5.0', cksum: ($archives.manifest.value.packages | get $name), yanked: false, features: {}, deps: $deps} | to json --raw | save --raw $path
    }
    let content = (verify-archive-contents (verify-third-party (verify-index $archives) $third))
    {f: $f, content: $content}
}

def full-fixture [] {
    let cargo = (tool cargo)
    let rustc = (tool rustc)
    let good = (fixture false)
    # /tmp may be a symlink on macOS, while the adapter requires a physical path.
    let physical = (do { cd $good.f.root; ^pwd -P } | str trim)
    let destination = ($physical | path join rehearsal)
    let receipt = (rehearse $good.content $destination $cargo $rustc)
    assert equal $receipt.outcome 'local-offline-metadata-rehearsal'
    assert equal $receipt.revision $good.f.revision
    assert equal $receipt.version '0.5.0'
    assert equal $receipt.inputs (bound-input-fingerprints $good.content)
    assert equal ($receipt.prefixes | length) 21
    assert equal $receipt.commands [['generate-lockfile' '--offline'] ['metadata' '--offline' '--locked' '--format-version' '1']]
    assert equal (open ($destination | path join receipt.json)) $receipt
    for n in 1..21 {
        let row = ($receipt.prefixes | get ($n - 1))
        let dir = ($destination | path join $'prefix-($n | fill -a right -c "0" -w 2)')
        assert equal $row.ordinal $n
        assert equal $row.crates ($PUBLISH | first $n)
        assert equal (open --raw ($dir | path join consumer Cargo.lock) | hash sha256) $row.lock_sha256
        assert equal (open --raw ($dir | path join metadata.json) | hash sha256) $row.metadata_sha256
        let metadata = (open ($dir | path join metadata.json))
        assert equal ($metadata.packages | where {|p| $p.name in $PUBLISH } | get name | sort) ($PUBLISH | first $n | sort)
        for name in ($PUBLISH | skip $n) {
            assert (not (($dir | path join registry $'($name)-0.5.0.crate') | path exists))
            assert (not (($dir | path join registry index (index-path $name)) | path exists))
        }
        if $n > 1 {
            let current = ($PUBLISH | get ($n - 1))
            let previous = ($PUBLISH | get ($n - 2))
            let pkg = ($metadata.packages | where name == $current | first)
            assert equal ($pkg.dependencies | get name) [$previous]
        }
    }
    let bad = (fixture true)
    let bad_root = (do { cd $bad.f.root; ^pwd -P } | str trim)
    let bad_destination = ($bad_root | path join rehearsal)
    let failure = (try { rehearse $bad.content $bad_destination $cargo $rustc | ignore; null } catch {|err| $err.msg })
    assert ($failure != null)
    assert ($failure | str contains 'prefix 1: offline lock generation failed')
    assert (not (($bad_destination | path join receipt.json) | path exists -n))
    assert (not (($bad_destination | path join '.receipt.json.pending') | path exists -n))
    assert (not (($bad_destination | path join prefix-02) | path exists -n))
    assert ((open --raw ($bad_destination | path join prefix-01 generate-stderr.txt)) | str contains 'fusuma-render')
    rm -r $good.f.root $bad.f.root
    print 'PASS: 21 synthetic prefix executions and early missing-future-dependency failure (not a release candidate).'
}

def 'test full rehearsal: opt-in explicitly required' [] {
    # Ordinary CI need not have Rust 1.90; main prints whether the full run ran.
    assert equal ($PUBLISH | length) 21
}

def main [] {
    run-tests
    if ($env.FUSUMA_TEST_RUST_190_FULL? | default '') == '1' {
        full-fixture
    } else {
        print 'Full synthetic 21-prefix execution NOT RUN; set FUSUMA_TEST_RUST_190_FULL=1 to require it.'
    }
}

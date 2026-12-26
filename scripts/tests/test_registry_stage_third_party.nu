#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../registry/index_identity.nu [index-path]
use ../registry/stage_third_party.nu [stage-third-party]

def rejected [body: closure] { try { do $body | ignore; false } catch { true } }

def fixture [] {
    let root = (($env.PWD | path join 'target' $'registry-stage-test-(random uuid)') | path expand)
    let index = ($root | path join source-index)
    let archives = ($root | path join source-archives)
    mkdir $index $archives
    let depbytes = ('archive-dep' | into binary)
    let leafbytes = ('archive-leaf' | into binary)
    $depbytes | save --raw ($archives | path join 'dep-1.0.0.crate')
    $leafbytes | save --raw ($archives | path join 'leaf-2.0.0.crate')
    let dep = ($depbytes | hash sha256)
    let leaf = ($leafbytes | hash sha256)
    let lock = $'version = 4
[[package]]
name = "dep"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "($dep)"
dependencies = ["leaf 2.0.0"]
[[package]]
name = "leaf"
version = "2.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "($leaf)"
'
    let lockpath = ($root | path join Cargo.lock)
    $lock | save --raw $lockpath
    let edge = {name: renamed_leaf, package: leaf, req: '^2', kind: normal, optional: true, default_features: false, features: ['foo'], target: 'cfg(unix)', registry: null}
    let rows = [
        {name: dep, vers: '1.0.0', cksum: $dep, deps: [$edge], features: {foo: ['dep:renamed_leaf']}, v: 2, yanked: false}
        {name: leaf, vers: '2.0.0', cksum: $leaf, deps: [], features: {}, yanked: false}
    ]
    for row in $rows {
        let path = ($index | path join (index-path $row.name))
        mkdir ($path | path dirname)
        (($row | to json --raw) + (char nl)) | save --raw $path
    }
    {root: $root, index: $index, archives: $archives, lock: $lockpath, out: ($root | path join staged)}
}

def 'test stage: exact locked rows and archive bytes with renamed optional target dependency' [] {
    let f = (fixture)
    let result = (stage-third-party $f.lock $f.index $f.archives $f.out)
    assert equal $result.packages 2
    assert equal $result.outcome 'local-third-party-inventory-only'
    let src = (open --raw ($f.index | path join (index-path dep)))
    assert equal (open --raw ($f.out | path join index (index-path dep))) $src
    assert equal (open --raw ($f.out | path join third-party 'leaf-2.0.0.crate') | into binary) ('archive-leaf' | into binary)
    assert (rejected { stage-third-party $f.lock $f.index $f.archives $f.out })
    rm -r $f.root
}

def 'test stage: missing duplicate mismatched inputs and output overlap reject' [] {
    for issue in [missing duplicate checksum archive overlap] {
        let f = (fixture)
        let file = ($f.index | path join (index-path dep))
        if $issue == missing { rm $file }
        if $issue == duplicate { let row = (open --raw $file); $row | save --append --raw $file }
        if $issue == checksum { (open --raw $file | decode utf-8 | str replace '"cksum":"' '"cksum":"0') | save --force --raw $file }
        if $issue == archive { 'changed' | save --force --raw ($f.archives | path join 'dep-1.0.0.crate') }
        let out = if $issue == overlap { $f.index | path join nested } else { $f.out }
        assert (rejected { stage-third-party $f.lock $f.index $f.archives $out })
        assert (not ($out | path exists -n))
        rm -r $f.root
    }
}

def main [] { run-tests }

def 'test stage: second version is selected and row metadata is preserved' [] {
    let f = (fixture)
    let bytes = ('another-leaf' | into binary)
    let checksum = ($bytes | hash sha256)
    $bytes | save --raw ($f.archives | path join 'leaf-3.0.0.crate')
    $'
[[package]]
name = "leaf"
version = "3.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "($checksum)"
' | save --append --raw $f.lock
    let file = ($f.index | path join (index-path leaf))
    (({name: leaf, vers: '3.0.0', cksum: $checksum, deps: [], features: {}, yanked: false} | to json --raw) + (char nl)) | save --append --raw $file
    let result = (stage-third-party $f.lock $f.index $f.archives $f.out)
    assert equal $result.packages 3
    assert equal ((open --raw ($f.out | path join index (index-path leaf))) | lines | length) 2
    rm -r $f.root
}

def 'test stage: bad resolved graph retains incomplete output and cannot be reused' [] {
    let f = (fixture)
    (open --raw $f.lock | str replace 'leaf 2.0.0' 'missing 2.0.0') | save --force --raw $f.lock
    assert (rejected { stage-third-party $f.lock $f.index $f.archives $f.out })
    assert ($f.out | path exists -n)
    assert (rejected { stage-third-party $f.lock $f.index $f.archives $f.out })
    rm -r $f.root
}

def 'test stage: symlink index component and unsupported lock source reject' [] {
    let f = (fixture)
    let folder = ($f.index | path join '3')
    let moved = ($f.root | path join hidden-index-part)
    mv $folder $moved
    ^ln -s $moved $folder
    assert (rejected { stage-third-party $f.lock $f.index $f.archives $f.out })
    rm $folder
    mv $moved $folder
    (open --raw $f.lock | str replace 'registry+https://github.com/rust-lang/crates.io-index' 'git+https://example.invalid') | save --force --raw $f.lock
    assert (rejected { stage-third-party $f.lock $f.index $f.archives $f.out })
    assert (not ($f.out | path exists -n))
    rm -r $f.root
}

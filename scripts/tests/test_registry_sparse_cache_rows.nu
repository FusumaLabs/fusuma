#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../registry/index_identity.nu [index-path]
use ../registry/sparse_cache_rows.nu [extract-sparse-rows sparse-rows]
use ../registry/stage_third_party.nu [stage-third-party]

def rejected [body: closure] { try { do $body | ignore; false } catch { true } }
def blob [parts: list<string>] { 0x[03 02 00 00 00] ++ (($parts | str join (char nul)) | into binary) }
def fixture [] {
    let root = (($env.PWD | path join target $'sparse-test-(random uuid)') | path expand)
    let cache = ($root | path join cache)
    let archives = ($root | path join archives)
    mkdir $cache $archives
    let archive = ('synthetic' | into binary)
    $archive | save --raw ($archives | path join dep-1.0.0.crate)
    let digest = ($archive | hash sha256)
    let row = ({name: dep, vers: '1.0.0', cksum: $digest, deps: [], features: {}, yanked: false} | to json --raw)
    let other = ({name: dep, vers: '0.1.0', cksum: ('0' | fill -w 64 -c '0'), deps: [], features: {}, yanked: false} | to json --raw)
    let file = ($cache | path join (index-path dep))
    mkdir ($file | path dirname)
    (blob ['etag: "fixture"' '0.1.0' $other '1.0.0' $row '']) | save --raw $file
    let lock = ($root | path join Cargo.lock)
    $'version = 4
[[package]]
name = "dep"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "($digest)"
' | save --raw $lock
    {root: $root, cache: $cache, file: $file, archives: $archives, lock: $lock, row: $row, out: ($root | path join rows)}
}

def 'test sparse cache extraction supplies exact bytes to third-party staging' [] {
    let f = (fixture)
    let original = (open --raw $f.file)
    let r = (extract-sparse-rows $f.lock $f.cache $f.out)
    assert equal $r.packages 1
    assert equal (open --raw ($f.out | path join (index-path dep))) ($f.row + (char nl))
    assert equal (open --raw $f.file) $original
    let stage = (stage-third-party $f.lock $f.out $f.archives ($f.root | path join staged))
    assert equal $stage.packages 1
    assert (rejected { extract-sparse-rows $f.lock $f.cache $f.out })
    rm -r $f.root
}

def 'test sparse cache rejects malformed or ambiguous entries' [] {
    let f = (fixture)
    let bytes = (open --raw $f.file | into binary)
    let invalid = [
        0x[02 02 00 00 00 00]
        ($bytes | bytes at 0..<(-1))
        (blob ['etag: "x"' '1.0.0' $f.row '1.0.0' $f.row ''])
        (blob ['etag: "x"' '2.0.0' $f.row ''])
        (blob ['etag: "x"' '1.0.0' ($f.row | str replace '"name":"dep"' '"name":"bad"') ''])
        (blob ['etag: "x"' '1.0.0' '{"name":"dep","name":"dep","vers":"1.0.0"}' ''])
        (blob ['new-validator: x' '1.0.0' $f.row ''])
        (blob ['etag: "x"' '1.0.0' $f.row 'unpaired' ''])
    ]
    for input in $invalid { assert (rejected { sparse-rows $input dep }) }
    rm -r $f.root
}

def 'test sparse cache rejects checksum unsupported source overlap and symlink' [] {
    for issue in [checksum source overlap symlink] {
        let f = (fixture)
        if $issue == checksum { (open --raw $f.lock | str replace -r 'checksum = "[a-f0-9]+"' $'checksum = "("0" | fill -w 64 -c "0")"') | save --force --raw $f.lock }
        if $issue == source { (open --raw $f.lock | str replace 'registry+https://github.com/rust-lang/crates.io-index' 'git+https://invalid') | save --force --raw $f.lock }
        if $issue == symlink {
            let part = ($f.cache | path join '3')
            mv $part ($f.root | path join moved)
            ^ln -s ($f.root | path join moved) $part
        }
        let out = if $issue == overlap { $f.cache | path join nested } else { $f.out }
        assert (rejected { extract-sparse-rows $f.lock $f.cache $out })
        assert (not ($out | path exists -n))
        rm -r $f.root
    }
}

def 'test sparse cache preserves two locked versions and rejects duplicate lock identities' [] {
    let f = (fixture)
    let digest = ('another' | into binary | hash sha256)
    let row = ({name: dep, vers: '2.0.0', cksum: $digest, deps: [], features: {}, yanked: false} | to json --raw)
    let first = (open --raw $f.file | into binary)
    (($first ++ (('2.0.0' + (char nul) + $row + (char nul)) | into binary))) | save --force --raw $f.file
    $'
[[package]]
name = "dep"
version = "2.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "($digest)"
' | save --append --raw $f.lock
    let r = (extract-sparse-rows $f.lock $f.cache $f.out)
    assert equal $r.packages 2
    assert equal (open --raw ($f.out | path join (index-path dep))) ($f.row + (char nl) + $row + (char nl))
    let lock = (open --raw $f.lock)
    ((char nl) + ($lock | lines | skip 1 | str join (char nl)) + (char nl)) | save --append --raw $f.lock
    assert (rejected { extract-sparse-rows $f.lock $f.cache ($f.root | path join dup) })
    rm -r $f.root
}

def main [] { run-tests }

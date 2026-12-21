#!/usr/bin/env nu
# Only synthetic index records and local scratch; no registry network or Cargo.
use std/assert
use runner.nu *
use ../project.nu [PUBLISH]
use ../registry/index_identity.nu [index-path inspect-index verify-index recheck-index]
use test_registry_archive.nu [fixture check]
const THIS_FILE = (path self)

def rejected [body: closure] { try { do $body | ignore; false } catch { true } }

def index-fixture [] {
    let root = $'/tmp/sumie/registry-index-fixture-(random uuid)'
    let index = ($root | path join 'index')
    mkdir $index
    let digest = ('0' | fill -w 64 -c '0')
    mut packages = {}
    for name in $PUBLISH {
        $packages = ($packages | upsert $name $digest)
        let file = ($index | path join (index-path $name))
        mkdir ($file | path dirname)
        {name: $name, vers: '1.2.3', cksum: $digest, yanked: false, deps: []} | to json --raw | save --raw $file
    }
    let foreign = ($index | path join (index-path 'Foreign'))
    mkdir ($foreign | path dirname)
    let one = ({name: 'Foreign', vers: '0.1.0', cksum: $digest} | to json --raw)
    let two = ({name: 'Foreign', vers: '0.2.0', cksum: $digest} | to json --raw)
    $"($one)\n($two)\n" | save --raw $foreign
    '{"dl":"unused"}' | save --raw ($index | path join 'config.json')
    {root: $root, index: $index, packages: $packages, digest: $digest, tsubo: ($index | path join (index-path 'tsubo'))}
}

def inspect-fixture [f: record] { inspect-index $f.index '1.2.3' $f.packages }

def 'test index path: Cargo layout lowercases and handles every length' [] {
    assert equal (index-path 'A') '1/a'
    assert equal (index-path 'AB') '2/ab'
    assert equal (index-path 'AbC') '3/a/abc'
    assert equal (index-path 'Tsubo') 'ts/ub/tsubo'
    for name in ['' '../a' 'a/b' 'abc def' '😄'] { assert (rejected { index-path $name }) }
}

def 'test index: canonical 21 candidates and multiple foreign versions' [] {
    let f = (index-fixture)
    let original = (open --raw $f.tsubo | from json | reject yanked)
    $original | to json --raw | save --force --raw $f.tsubo
    let snapshot = (inspect-fixture $f)
    assert equal ($snapshot | length) 23
}

def 'test index: incorrect name version checksum and yank rejected' [] {
    for issue in ['name' 'version' 'digest' 'yanked' 'yank-null' 'missing'] {
        let f = (index-fixture)
        let row = (open --raw $f.tsubo | from json)
        if $issue == 'missing' {
            mv $f.tsubo ($f.root | path join 'removed')
        } else {
            let altered = match $issue {
                'name' => { $row | update name 'wrong' }
                'version' => { $row | update vers '2.0.0' }
                'digest' => { $row | update cksum ('1' | fill -w 64 -c '1') }
                'yanked' => { $row | update yanked true }
                'yank-null' => { $row | update yanked null }
            }
            $altered | to json --raw | save --force --raw $f.tsubo
        }
        assert (rejected { inspect-fixture $f })
    }
}

def 'test index: duplicate candidate, extra version and duplicate JSON rejected' [] {
    for issue in ['duplicate' 'extra-version' 'duplicate-key' 'duplicate-foreign'] {
        let f = (index-fixture)
        let row = (open --raw $f.tsubo | from json)
        if $issue == 'duplicate-key' {
            $'{"name":"tsubo","na\u006de":"tsubo","vers":"1.2.3","cksum":"($f.digest)"}' | save --force --raw $f.tsubo
        } else if $issue == 'duplicate-foreign' {
            let foreign = ($f.index | path join (index-path 'Foreign'))
            let content = (open --raw $foreign)
            $content | save --append --raw $foreign
        } else {
            let extra = if $issue == 'extra-version' { $row | update vers '0.0.9' } else { $row }
            $"\n($extra | to json --raw)\n" | save --append --raw $f.tsubo
        }
        assert (rejected { inspect-fixture $f })
    }
}

def 'test index: wrong path and hidden candidate record rejected' [] {
    for issue in ['path' 'case' 'hidden'] {
        let f = (index-fixture)
        if $issue == 'path' {
            let wrong = ($f.index | path join 'zz' 'zz' 'tsubo')
            mkdir ($wrong | path dirname)
            mv $f.tsubo $wrong
        } else if $issue == 'case' {
            let upper = ($f.tsubo | path dirname | path join 'TSUBO')
            mv $f.tsubo ($f.root | path join 'temporary')
            mv ($f.root | path join 'temporary') $upper
        } else {
            let foreign = ($f.index | path join (index-path 'Foreign'))
            let row = (open --raw $f.tsubo | from json | to json --raw)
            $"($row)\n" | save --append --raw $foreign
        }
        assert (rejected { inspect-fixture $f })
    }
}

def 'test index: symlink, invalid UTF8 and malformed lines rejected' [] {
    for issue in ['file-symlink' 'dir-symlink' 'root-symlink' 'config-symlink' 'utf8' 'malformed' 'blank'] {
        let f = (index-fixture)
        if $issue == 'file-symlink' {
            let target = ($f.root | path join 'real')
            mv $f.tsubo $target
            let made = (do { ^ln -s $target $f.tsubo } | complete)
            assert equal $made.exit_code 0
        } else if $issue == 'dir-symlink' {
            let dir = ($f.index | path join 'redirect')
            let made = (do { ^ln -s ($f.root | path join 'missing') $dir } | complete)
            assert equal $made.exit_code 0
        } else if $issue == 'root-symlink' {
            let dest = ($f.root | path join 'index-alias')
            let made = (do { ^ln -s $f.index $dest } | complete)
            assert equal $made.exit_code 0
            assert (rejected { inspect-index $dest '1.2.3' $f.packages })
            continue
        } else if $issue == 'config-symlink' {
            let config = ($f.index | path join 'config.json')
            let target = ($f.root | path join 'config-real')
            mv $config $target
            let made = (do { ^ln -s $target $config } | complete)
            assert equal $made.exit_code 0
        } else if $issue == 'utf8' {
            0x[ff] | save --force --raw $f.tsubo
        } else if $issue == 'blank' {
            "\n\n" | save --append --raw $f.tsubo
        } else {
            '{' | save --force --raw $f.tsubo
        }
        assert (rejected { inspect-fixture $f })
    }
}

def 'test index: integrated archive attribution and exact repeat' [] {
    let f = (fixture)
    let archive = (check $f)
    let candidate = $archive.manifest.value
    let index = ($f.registry | path join 'index')
    mkdir $index
    for name in $PUBLISH {
        let file = ($index | path join (index-path $name))
        mkdir ($file | path dirname)
        {name: $name, vers: '1.2.3', cksum: ($candidate.packages | get $name), yanked: false} | to json --raw | save --raw $file
    }
    let checked = (verify-index $archive)
    assert equal (recheck-index $checked).snapshot $checked.snapshot
    let script = ($THIS_FILE | path dirname | path join '../registry/index_identity.nu' | path expand --strict)
    let cli = (do { ^nu $script --receipt $f.receipt --registry $f.registry --output $f.output --source $f.repo --revision $f.revision --version '1.2.3' --manifest $f.manifest } | complete)
    assert equal $cli.exit_code 0
    assert ($cli.stdout | str contains 'dependency resolution, signatures and provenance are not verified')
    let target = ($index | path join (index-path 'tsubo'))
    let original = (open --raw $target | into binary)
    ' ' | save --append --raw $target
    assert (rejected { recheck-index $checked })
    $original | save --force --raw $target
    let receipt = (open --raw $f.receipt | into binary)
    ' ' | save --append --raw $f.receipt
    assert (rejected { recheck-index $checked })
    $receipt | save --force --raw $f.receipt
    'x' | save --append --raw ($f.registry | path join 'tsubo-1.2.3.crate')
    assert (rejected { recheck-index $checked })
    assert (not ($f.output | path exists -n))
}

def main [] { run-tests }

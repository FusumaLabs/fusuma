#!/usr/bin/env nu
# Synthetic local repositories and tiny tarballs; no Cargo or network.
use std/assert
use runner.nu *
use ../project.nu [PUBLISH]
use ../registry/git_attribution.nu [verify-attribution]
use ../registry/archive_identity.nu [verify-archives recheck-archives]
const THIS_FILE = (path self)

def git [repo: path, ...args: string] {
    let r = (with-env {} {
        let unsafe = ($env | columns | where {|n| $n | str uppercase | str starts-with 'GIT_'})
        for n in $unsafe { hide-env $n }
        with-env {GIT_CONFIG_NOSYSTEM: '1', GIT_CONFIG_GLOBAL: '/dev/null', GIT_TERMINAL_PROMPT: '0'} {
            do { ^git -C $repo -c commit.gpgsign=false -c core.hooksPath=/dev/null ...$args } | complete
        }
    })
    if $r.exit_code != 0 { error make {msg: $'fixture git failed: ($r.stderr)'} }
    $r.stdout | str trim
}

def rejected [body: closure] { try { do $body | ignore; false } catch { true } }

def package [f: record, name: string] {
    let root = $'($name)-($f.version)'
    let result = (with-env {COPYFILE_DISABLE: '1'} { do { ^tar -C $f.build -czf ($f.registry | path join $'($root).crate') $root } | complete })
    if $result.exit_code != 0 { error make {msg: $'fixture tar failed: ($result.stderr)'} }
}

def inventory [f: record] {
    mut packages = {}
    for name in $PUBLISH {
        let path = ($f.registry | path join $'($name)-($f.version).crate')
        $packages = ($packages | upsert $name (open --raw $path | hash sha256))
    }
    {source_revision: $f.revision, version: $f.version, packages: $packages} | to json --raw | save --force --raw $f.manifest
}

export def fixture [lock?: string, --version: string = '1.2.3', --chain, --first-future] {
    let root = $'/tmp/sumie/registry-archive-fixture-(random uuid)'
    let repo = ($root | path join 'repo')
    let registry = ($root | path join 'registry')
    let build = ($root | path join 'build')
    mkdir $repo $registry $build ($repo | path join 'scripts')
    git $repo -- init --quiet --object-format=sha1 --template= | ignore
    git $repo -- config user.name fixture | ignore
    git $repo -- config user.email fixture@example.invalid | ignore
    $'[workspace.package]
version = "($version)"
' | save --raw ($repo | path join 'Cargo.toml')
    open --raw ($THIS_FILE | path dirname | path join '../project.nu') | save --raw ($repo | path join 'scripts' 'project.nu')
    for name in $PUBLISH {
        let dir = ($repo | path join 'crates' $name)
        mkdir $dir
        $'[package]
name = "($name)"
version.workspace = true
' | save --raw ($dir | path join 'Cargo.toml')
    }
    git $repo -- add Cargo.toml crates scripts/project.nu | ignore
    if $lock != null {
        $lock | save --raw ($repo | path join 'Cargo.lock')
        git $repo -- add Cargo.lock | ignore
    }
    git $repo -- commit --quiet -m candidate | ignore
    let revision = (git $repo -- rev-parse HEAD)
    let receipt = ($root | path join 'approval.json')
    {source_revision: $revision, version: $version, accepted_commits: [$revision], accepted_by: 'owner', acceptance_reference: 'decision'} | to json --raw | save --raw $receipt
    let f = {root: $root, repo: $repo, registry: $registry, build: $build, receipt: $receipt, revision: $revision, version: $version, output: ($root | path join 'output'), manifest: ($root | path join 'candidate.json')}
    for item in ($PUBLISH | enumerate) {
        let name = $item.item
        let dir = ($build | path join $'($name)-($version)')
        mkdir ($dir | path join src)
        let dep = if $first_future and $item.index == 0 { $PUBLISH.1 } else if $chain and $item.index > 0 { $PUBLISH | get ($item.index - 1) } else { null }
        let extra = if $dep == null { '' } else { $'[dependencies]
($dep) = { version = "=($version)", default-features = false }
' }
        $'[package]
name = "($name)"
version = "($version)"
($extra)' | save --raw ($dir | path join 'Cargo.toml')
        'pub fn fixture() {}' | save --raw ($dir | path join src lib.rs)
        {git: {sha1: $revision}, path_in_vcs: $'crates/($name)'} | to json --raw | save --raw ($dir | path join '.cargo_vcs_info.json')
        package $f $name
    }
    inventory $f
    $f
}

export def check [f: record] {
    let att = (verify-attribution $f.receipt $f.registry $f.output $f.repo $f.revision $f.version)
    verify-archives $att $f.manifest
}

def 'test archive identity: clean inventory and repeat' [] {
    let f = (fixture)
    let raw = (open --raw $f.manifest | into binary)
    let checked = (check $f)
    assert equal $checked.manifest.bytes $raw
    assert equal (recheck-archives $checked).manifest.bytes $raw
    assert (not ($f.output | path exists -n))
}

def 'test archive identity: missing extra symlink and changed bytes rejected' [] {
    for issue in ['missing' 'extra' 'extra-uppercase' 'symlink' 'changed'] {
        let f = (fixture)
        let path = ($f.registry | path join 'tsubo-1.2.3.crate')
        if $issue == 'missing' { mv $path ($f.root | path join 'moved') }
        if $issue == 'extra' { 'extra' | save --raw ($f.registry | path join 'other-1.2.3.crate') }
        if $issue == 'extra-uppercase' { 'extra' | save --raw ($f.registry | path join 'other-1.2.3.CRATE') }
        if $issue == 'symlink' {
            let target = ($f.root | path join 'archive')
            mv $path $target
            let result = (do { ^ln -s $target $path } | complete)
            assert equal $result.exit_code 0
        }
        if $issue == 'changed' { 'tampered' | save --append --raw $path }
        assert (rejected { check $f })
    }
}

def 'test archive identity: manifest must match attribution and exact set' [] {
    for issue in ['version' 'revision' 'missing' 'extra' 'digest' 'duplicate'] {
        let f = (fixture)
        let json = (open --raw $f.manifest | from json)
        if $issue == 'duplicate' {
            $'{"source_revision":"($f.revision)","source_revision":"($f.revision)"}' | save --force --raw $f.manifest
        } else {
            let altered = match $issue {
                'version' => { $json | update version '9.9.9' }
                'revision' => { $json | update source_revision 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa' }
                'missing' => { $json | reject packages.tsubo }
                'extra' => { $json | upsert packages.other ('0' | fill -w 64 -c '0') }
                'digest' => { $json | update packages.tsubo ('0' | fill -w 64 -c '0') }
            }
            $altered | to json --raw | save --force --raw $f.manifest
        }
        assert (rejected { check $f })
    }
}

def 'test archive identity: embedded identity and VCS must match' [] {
    for issue in ['name' 'version' 'sha' 'dirty' 'dirty-null' 'path' 'duplicate-vcs' 'missing-vcs'] {
        let f = (fixture)
        let dir = ($f.build | path join 'tsubo-1.2.3')
        if $issue in ['name' 'version'] {
            let name = if $issue == 'name' { 'wrong' } else { 'tsubo' }
            let version = if $issue == 'version' { '9.9.9' } else { '1.2.3' }
            $'[package]
name = "($name)"
version = "($version)"
' | save --force --raw ($dir | path join 'Cargo.toml')
        } else if $issue == 'duplicate-vcs' {
            $'{"git":{"sha1":"($f.revision)","\u0073ha1":"($f.revision)"},"path_in_vcs":"crates/tsubo"}' | save --force --raw ($dir | path join '.cargo_vcs_info.json')
        } else if $issue == 'missing-vcs' {
            mv ($dir | path join '.cargo_vcs_info.json') ($f.root | path join 'missing-vcs')
        } else {
            let sha = if $issue == 'sha' { 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa' } else { $f.revision }
            let dirty = if $issue == 'dirty-null' { null } else { $issue == 'dirty' }
            let path = if $issue == 'path' { 'wrong' } else { 'crates/tsubo' }
            {git: {sha1: $sha, dirty: $dirty}, path_in_vcs: $path} | to json --raw | save --force --raw ($dir | path join '.cargo_vcs_info.json')
        }
        package $f tsubo
        inventory $f
        assert (rejected { check $f })
    }
}

def 'test archive identity: duplicate metadata, symlink and wrong root rejected' [] {
    for issue in ['duplicate' 'symlink' 'root'] {
        let f = (fixture)
        let dir = ($f.build | path join 'tsubo-1.2.3')
        let output = ($f.registry | path join 'tsubo-1.2.3.crate')
        if $issue == 'duplicate' {
            'benign' | save --raw ($dir | path join 'README')
            let plain = ($f.root | path join 'duplicate.tar')
            let one = (do { ^tar -C $f.build -cf $plain 'tsubo-1.2.3' } | complete)
            let two = (do { ^tar -C $f.build -rf $plain 'tsubo-1.2.3/README' } | complete)
            assert equal $one.exit_code 0
            assert equal $two.exit_code 0
            ^gzip -c $plain | save --force --raw $output
        } else if $issue == 'symlink' {
            let link = (do { ^ln -s Cargo.toml ($dir | path join 'alias') } | complete)
            assert equal $link.exit_code 0
            package $f tsubo
        } else {
            let plain = ($f.root | path join 'wrong-root.tar')
            let one = (do { ^tar -C $f.build -cf $plain 'tsubo-1.2.3' } | complete)
            let two = (do { ^tar -C $f.build -rf $plain 'sumie-1.2.3/Cargo.toml' } | complete)
            assert equal $one.exit_code 0
            assert equal $two.exit_code 0
            ^gzip -c $plain | save --force --raw $output
        }
        inventory $f
        assert (rejected { check $f })
    }
}

def 'test archive identity: malformed archive rejected even with matching digest' [] {
    let f = (fixture)
    'not a gzip tar' | save --force --raw ($f.registry | path join 'tsubo-1.2.3.crate')
    inventory $f
    assert (rejected { check $f })
}

def 'test archive identity: parsed inventory must match retained bytes' [] {
    let f = (fixture)
    let checked = (check $f)
    let forged = ($checked | update manifest.value.version '9.9.9')
    assert (rejected { recheck-archives $forged })
}

def 'test archive identity: receipt candidate and archive changes rejected on repeat' [] {
    for issue in ['receipt' 'manifest' 'archive' 'source'] {
        let f = (fixture)
        let checked = (check $f)
        if $issue == 'receipt' { ' ' | save --append --raw $f.receipt }
        if $issue == 'manifest' { ' ' | save --append --raw $f.manifest }
        if $issue == 'archive' { 'x' | save --append --raw ($f.registry | path join 'tsubo-1.2.3.crate') }
        if $issue == 'source' { ' ' | save --append --raw ($f.repo | path join 'Cargo.toml') }
        assert (rejected { recheck-archives $checked })
    }
}

def 'test archive identity: standalone CLI is read-only' [] {
    let f = (fixture)
    let script = ($THIS_FILE | path dirname | path join '../registry/archive_identity.nu' | path expand --strict)
    let result = (do { ^nu $script --receipt $f.receipt --registry $f.registry --output $f.output --source $f.repo --revision $f.revision --version '1.2.3' --manifest $f.manifest } | complete)
    assert equal $result.exit_code 0
    assert ($result.stdout | str contains 'signatures, index, resolution and Cargo are not verified')
    assert (not ($f.output | path exists -n))
}

def main [] { run-tests }

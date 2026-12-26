#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/release_preflight.nu [check-candidate verify-versions]
use ../ci/release_changelog_preview.nu [preview]
use ../ci/ensure_git_cliff.nu [matches]

def 'test release preflight: exact cliff version required' [] {
    assert (matches 'git-cliff 2.14.2')
    assert (matches "git-cliff 2.14.2\n")
    assert not (matches 'git-cliff 2.14.1')
    assert not (matches 'git-cliff 2.14.20')
    assert not (matches '')
}

def rejected [body: closure] { try { do $body | ignore; false } catch { true } }
def fixture [] {
    # mktemp uses the platform's temporary directory even when TMPDIR is unset.
    let made = (do { ^mktemp -d } | complete)
    if $made.exit_code != 0 { error make {msg: 'cannot create release preflight fixture directory'} }
    let root = ($made.stdout | str trim)
    mkdir ($root | path join crates alpha) ($root | path join fuzz)
    '[workspace]
members = ["crates/alpha"]
[workspace.package]
version = "0.5.0"
[workspace.dependencies]
alpha = { path = "crates/alpha", version = "0.5.0" }
' | save --raw ($root | path join Cargo.toml)
    '[package]
name = "alpha"
version.workspace = true
' | save --raw ($root | path join crates alpha Cargo.toml)
    'version = 4
[[package]]
name = "alpha"
version = "0.5.0"
' | save --raw ($root | path join Cargo.lock)
    '[dependencies]
alpha = { path = "../crates/alpha" }
' | save --raw ($root | path join fuzz Cargo.toml)
    'version = 4
[[package]]
name = "alpha"
version = "0.5.0"
' | save --raw ($root | path join fuzz Cargo.lock)
    do { cd $root; ^git init -q; ^git config user.name Fixture; ^git config user.email fixture@example.invalid; ^git add Cargo.toml Cargo.lock fuzz crates; ^git commit -qm 'fixture'; }
    let sha = (do { cd $root; ^git rev-parse HEAD } | str trim)
    {root: $root, sha: $sha}
}

def 'test release preflight: fixture works with TMPDIR unset' [] {
    with-env {} {
        if 'TMPDIR' in ($env | columns) { hide-env TMPDIR }
        let f = (fixture)
        let outcome = (try { check-candidate $f.root $f.sha | ignore; null } catch {|e| $e })
        rm -r $f.root
        if $outcome != null { error make $outcome }
    }
}

def 'test release preflight: clean exact candidate and dirty or wrong source' [] {
    let f = (fixture)
    let outcome = (try {
        let x = (check-candidate $f.root $f.sha)
        assert equal $x.outcome 'local-read-only-version-check'
        assert equal $x.members 1
        assert (rejected { check-candidate $f.root ('0' | fill -w 40 -c '0') })
        assert (rejected { check-candidate $f.root 'v0.5.0' })
        'untracked' | save ($f.root | path join dirty)
        assert (rejected { check-candidate $f.root $f.sha })
        rm ($f.root | path join dirty)
        assert equal (check-candidate $f.root $f.sha) $x
        null
    } catch {|e| $e })
    rm -r $f.root
    if $outcome != null { error make $outcome }
}

def 'test release preflight: independently reject stale dependency or either lock' [] {
    let w = {workspace: {package: {version: '0.5.0'}, dependencies: {alpha: {path: 'crates/alpha', version: '0.5.0'}}}}
    let members = [{package: {name: alpha, version: {workspace: true}}}]
    let good = {package: [{name: alpha, version: '0.5.0'}]}
    let stale = {package: [{name: alpha, version: '0.4.0'}]}
    let fuzz = {dependencies: {alpha: {path: '../crates/alpha'}}}
    verify-versions $w $members $good $good $fuzz '0.5.0'
    assert (rejected { verify-versions $w $members $stale $good $fuzz '0.5.0' })
    assert (rejected { verify-versions $w $members $good $stale $fuzz '0.5.0' })
    assert (rejected { verify-versions ($w | update workspace.dependencies.alpha.version '0.4.0') $members $good $good $fuzz '0.5.0' })
    assert (rejected { verify-versions ($w | update workspace.package.version '0.4.0') $members $good $good $fuzz '0.5.0' })
    assert (rejected { verify-versions $w [{package: {name: alpha, version: '0.5.0'}}] $good $good $fuzz '0.5.0' })
    assert (rejected { verify-versions $w $members $good {package: []} $fuzz '0.5.0' })
    assert (rejected { verify-versions $w $members {package: [{name: alpha, version: '0.5.0', source: 'registry+x'}]} $good $fuzz '0.5.0' })
    let private = [{package: {name: alpha, version: {workspace: true}, publish: false}}]
    let unversioned = ($w | reject workspace.dependencies.alpha.version)
    verify-versions $unversioned $private $good $good $fuzz '0.5.0'
    assert (rejected { verify-versions $unversioned $members $good $good $fuzz '0.5.0' })
    assert (rejected { verify-versions $w ($members | append $members) $good $good $fuzz '0.5.0' })
}

def 'test changelog preview: fixed base and timestamp reproduce without a tag or edits' [] {
    let f = (fixture)
    let result = (try {
        '[changelog]
body = "{{ version }} {{ timestamp }}\\n"
[git]
conventional_commits = true
' | save --raw ($f.root | path join cliff.toml)
        do { cd $f.root; ^git add cliff.toml; ^git commit -qm 'chore: configure changelog'; ^git tag -a v0.4.0 -m previous }
        let previous = (do { cd $f.root; ^git rev-parse HEAD } | str trim)
        'change' | save ($f.root | path join feature)
        do { cd $f.root; ^git add feature; ^git commit -qm 'feat: synthetic change' }
        let base = (do { cd $f.root; ^git rev-parse HEAD } | str trim)
        let a = (preview $f.root $base v0.4.0 $previous)
        sleep 1sec
        let b = (preview $f.root $base v0.4.0 $previous)
        assert equal $a $b
        assert ($a | str contains 'v0.5.0')
        let seconds = (do { cd $f.root; ^git show -s '--format=%ct' $base } | str trim)
        assert ($a | str contains $seconds)
        assert (rejected { preview $f.root $base v0.4.0 ('0' | fill -w 40 -c '0') })
        'dirty' | save ($f.root | path join dirty)
        assert (rejected { preview $f.root $base v0.4.0 $previous })
        rm ($f.root | path join dirty)
        do { cd $f.root; ^git tag v0.5.0 }
        assert (rejected { preview $f.root $base v0.4.0 $previous })
        do { cd $f.root; ^git tag -d v0.5.0 | ignore }
        assert ((do { cd $f.root; ^git tag --list v0.5.0 } | str trim | is-empty))
        assert ((do { cd $f.root; ^git status --porcelain } | str trim | is-empty))
        null
    } catch {|e| $e })
    rm -r $f.root
    if $result != null { error make $result }
}

def main [] { run-tests }

#!/usr/bin/env nu
# Tiny local Git fixtures; no Cargo, network, or cleanup of another run.
use std/assert
use runner.nu *
use ../registry/git_attribution.nu [verify-attribution recheck-attribution]
use ../project.nu [PUBLISH]
const THIS_FILE = (path self)

def git [repo: path, ...args: string] {
    let r = (with-env {} {
        let unsafe = ($env | columns | where {|name| ($name | str uppercase | str starts-with 'GIT_') })
        for name in $unsafe { hide-env $name }
        with-env {GIT_CONFIG_NOSYSTEM: '1', GIT_CONFIG_GLOBAL: '/dev/null', GIT_TERMINAL_PROMPT: '0'} {
            do { ^git -C $repo -c commit.gpgsign=false -c core.hooksPath=/dev/null ...$args } | complete
        }
    })
    if $r.exit_code != 0 { error make {msg: $'fixture git failed: ($r.stderr)'} }
    $r.stdout | str trim
}

def rejected [body: closure] { try { do $body | ignore; false } catch { true } }

def fixture [] {
    let root = $'/tmp/sumie/registry-git-fixture-(random uuid)'
    let repo = ($root | path join 'repo')
    let registry = ($root | path join 'registry')
    mkdir $repo $registry
    git $repo -- init --quiet --object-format=sha1 --template= | ignore
    git $repo -- config user.name fixture | ignore
    git $repo -- config user.email fixture@example.invalid | ignore
    '[workspace.package]
version = "1.2.3"
' | save --raw ($repo | path join 'Cargo.toml')
    mkdir ($repo | path join 'scripts')
    let project = ($THIS_FILE | path dirname | path join '../project.nu')
    open --raw $project | save --raw ($repo | path join 'scripts' 'project.nu')
    for name in $PUBLISH {
        let dir = ($repo | path join 'crates' $name)
        mkdir $dir
        let version = if $name == 'tsubo' { 'version = "1.2.3"' } else { 'version.workspace = true' }
        $'[package]
name = "($name)"
($version)
' | save --raw ($dir | path join 'Cargo.toml')
    }
    git $repo -- add Cargo.toml crates scripts/project.nu | ignore
    git $repo -- commit --quiet -m initial | ignore
    let ancestor = (git $repo -- rev-parse HEAD)
    'content' | save --raw ($repo | path join 'tracked')
    git $repo -- add tracked | ignore
    git $repo -- commit --quiet -m candidate | ignore
    let revision = (git $repo -- rev-parse HEAD)
    let receipt = ($root | path join 'approval.json')
    let raw = ({source_revision: $revision, version: '1.2.3', accepted_commits: [$ancestor], accepted_by: 'owner', acceptance_reference: 'decision'} | to json --raw | into binary)
    $raw | save --raw $receipt
    {root: $root, repo: $repo, registry: $registry, output: ($root | path join 'output'), receipt: $receipt, raw: $raw, revision: $revision, ancestor: $ancestor}
}

def check [f: record] { verify-attribution $f.receipt $f.registry $f.output $f.repo $f.revision '1.2.3' }

def 'test registry git: clean candidate and exact receipt recheck' [] {
    let f = (fixture)
    let checked = (check $f)
    assert equal $checked.input.receipt.bytes $f.raw
    assert equal (recheck-attribution $checked).input.receipt.bytes $f.raw
    assert (not ($f.output | path exists -n))
}

def 'test registry git: dirty tracked and staged and untracked rejected' [] {
    for kind in ['tracked' 'staged' 'untracked'] {
        let f = (fixture)
        if $kind == 'untracked' {
            'untracked' | save --raw ($f.repo | path join 'extra')
        } else {
            'edited' | save --raw --force ($f.repo | path join 'tracked')
            if $kind == 'staged' { git $f.repo -- add tracked | ignore }
        }
        assert (rejected { check $f })
    }
}

def 'test registry git: source must be root and HEAD must match' [] {
    let f = (fixture)
    mkdir ($f.repo | path join 'subdir')
    assert (rejected { verify-attribution $f.receipt $f.registry $f.output ($f.repo | path join 'subdir') $f.revision '1.2.3' })
    git $f.repo -- checkout --quiet --detach $f.ancestor | ignore
    assert (rejected { check $f })
}

def 'test registry git: output inside source including symlink is rejected' [] {
    let f = (fixture)
    let alias = ($f.root | path join 'source-alias')
    let linked = (do { ^ln -s $f.repo $alias } | complete)
    assert equal $linked.exit_code 0
    for output in [($f.repo | path join 'new') ($alias | path join 'new')] {
        assert (rejected { verify-attribution $f.receipt $f.registry $output $f.repo $f.revision '1.2.3' })
    }
}

def 'test registry git: unaccepted ancestry is rejected' [] {
    let f = (fixture)
    let tree = (git $f.repo -- rev-parse 'HEAD^{tree}')
    let unrelated = (git $f.repo -- commit-tree $tree -m unrelated)
    for commits in [[$f.ancestor $unrelated] ['ffffffffffffffffffffffffffffffffffffffff']] {
        let raw = ({source_revision: $f.revision, version: '1.2.3', accepted_commits: $commits, accepted_by: 'owner', acceptance_reference: 'decision'} | to json --raw)
        $raw | save --raw --force $f.receipt
        assert (rejected { check $f })
    }
}

def 'test registry git: committed version differs from approval' [] {
    let f = (fixture)
    # All crate versions inherit so only the committed workspace check can
    # reject this mismatch; an explicit crate mismatch must not mask it.
    '[package]
name = "tsubo"
version.workspace = true
' | save --force --raw ($f.repo | path join 'crates' 'tsubo' 'Cargo.toml')
    git $f.repo -- add crates/tsubo/Cargo.toml | ignore
    git $f.repo -- commit --quiet -m inherit | ignore
    let revision = (git $f.repo -- rev-parse HEAD)
    let raw = ({source_revision: $revision, version: '9.9.9', accepted_commits: [$f.ancestor], accepted_by: 'owner', acceptance_reference: 'decision'} | to json --raw)
    $raw | save --raw --force $f.receipt
    assert (rejected { verify-attribution $f.receipt $f.registry $f.output $f.repo $revision '9.9.9' })
}

def 'test registry git: each committed expected crate has matching name and version' [] {
    for bad in ['version' 'name' 'missing' 'publish-list-source'] {
        let f = (fixture)
        let file = ($f.repo | path join 'crates' 'tsubo' 'Cargo.toml')
        if $bad == 'version' { '[package]
name = "tsubo"
version = "9.9.9"
' | save --force --raw $file }
        if $bad == 'name' { '[package]
name = "wrong"
version.workspace = true
' | save --force --raw $file }
        if $bad == 'missing' { git $f.repo -- rm --quiet crates/tsubo/Cargo.toml | ignore }
        if $bad == 'publish-list-source' {
            '# changed publish script' | save --append --raw ($f.repo | path join 'scripts' 'project.nu')
            git $f.repo -- add scripts/project.nu | ignore
        } else if $bad != 'missing' { git $f.repo -- add crates/tsubo/Cargo.toml | ignore }
        git $f.repo -- commit --quiet -m invalid | ignore
        let revision = (git $f.repo -- rev-parse HEAD)
        let raw = ({source_revision: $revision, version: '1.2.3', accepted_commits: [$f.ancestor], accepted_by: 'owner', acceptance_reference: 'decision'} | to json --raw)
        $raw | save --force --raw $f.receipt
        assert (rejected { verify-attribution $f.receipt $f.registry $f.output $f.repo $revision '1.2.3' })
    }
}

def 'test registry git: modified tracked files hidden by index flags are rejected' [] {
    for flag in ['--assume-unchanged' '--skip-worktree'] {
        let f = (fixture)
        git $f.repo -- update-index $flag tracked | ignore
        'hidden dirty' | save --force --raw ($f.repo | path join 'tracked')
        assert (rejected { check $f })
    }
}

def 'test registry git: recheck derives approval from retained bytes' [] {
    let f = (fixture)
    let checked = (check $f)
    let forged = ($checked | update input.receipt.value.accepted_commits [])
    assert (rejected { recheck-attribution $forged })
}

def 'test registry git: repeat rejects changed bytes and changed checkout' [] {
    let f = (fixture)
    let checked = (check $f)
    ' ' | save --append --raw $f.receipt
    assert (rejected { recheck-attribution $checked })
    $f.raw | save --force --raw $f.receipt
    'dirty' | save --force --raw ($f.repo | path join 'tracked')
    assert (rejected { recheck-attribution $checked })
}

def 'test registry git: ambient Git environment cannot redirect' [] {
    let f = (fixture)
    with-env {GIT_DIR: /does-not-exist, GIT_WORK_TREE: /does-not-exist, GIT_INDEX_FILE: /does-not-exist, GIT_CONFIG_COUNT: '1', GIT_CONFIG_KEY_0: 'core.bare', GIT_CONFIG_VALUE_0: 'true'} {
        let checked = (check $f)
        assert equal (recheck-attribution $checked).input.receipt.bytes $f.raw
    }
}

def 'test registry git: replacement refs cannot rewrite ancestry' [] {
    let f = (fixture)
    git $f.repo -- replace $f.revision $f.ancestor | ignore
    assert equal (check $f).input.receipt.bytes $f.raw
}

def 'test registry git: graft file cannot rewrite ancestry' [] {
    let f = (fixture)
    mkdir ($f.repo | path join '.git' 'info')
    $f.revision | save --raw ($f.repo | path join '.git' 'info' 'grafts')
    assert equal (check $f).input.receipt.bytes $f.raw
}

def 'test registry git: standalone CLI is read-only and checks source' [] {
    let f = (fixture)
    let script = ($env.CURRENT_FILE | path dirname | path join '../registry/git_attribution.nu' | path expand --strict)
    let good = (do { ^nu $script --receipt $f.receipt --registry $f.registry --output $f.output --source $f.repo --revision $f.revision --version '1.2.3' } | complete)
    assert equal $good.exit_code 0
    assert ($good.stdout | str contains 'Git attribution preflight only')
    let bad = (do { ^nu $script --receipt $f.receipt --registry $f.registry --output $f.output --source $f.repo --revision $f.ancestor --version '1.2.3' } | complete)
    assert ($bad.exit_code != 0)
    assert (not ($f.output | path exists -n))
}

def main [] { run-tests }

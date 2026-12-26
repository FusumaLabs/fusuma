#!/usr/bin/env nu
# Tiny local archives and a synthetic Git repository, not a release candidate.
use std/assert
use runner.nu *
use ../project.nu [PUBLISH]
use ../registry/index_identity.nu [index-path]
use ../registry/candidate_inputs.nu [verify-candidate-inputs]
const ROOT = (path self | path dirname | path dirname | path dirname)

def git [repo: path, ...args: string] {
    let r = (with-env {GIT_CONFIG_NOSYSTEM: '1', GIT_CONFIG_GLOBAL: '/dev/null', GIT_TERMINAL_PROMPT: '0'} {
        do { ^git -C $repo -c commit.gpgsign=false -c core.hooksPath=/dev/null ...$args } | complete
    })
    if $r.exit_code != 0 { error make {msg: $'fixture git failed: ($r.stderr)'} }
    $r.stdout | str trim
}

def fixture [] {
    let root = ($ROOT | path join $'.candidate-input-test-(random uuid)')
    let repo = ($root | path join repo)
    let registry = ($root | path join registry)
    let third = ($root | path join third)
    let build = ($root | path join build)
    mkdir $repo $registry $third $build ($repo | path join scripts)
    git $repo -- init --quiet --object-format=sha1 --template= | ignore
    git $repo -- config user.name fixture | ignore
    git $repo -- config user.email fixture@example.invalid | ignore
    '[workspace.package]
version = "1.2.3"
' | save --raw ($repo | path join Cargo.toml)
    'version = 4
[[package]]
name = "fixture"
version = "1.2.3"
' | save --raw ($repo | path join Cargo.lock)
    open --raw ($ROOT | path join scripts project.nu) | save --raw ($repo | path join scripts project.nu)
    for name in $PUBLISH {
        let dir = ($repo | path join crates $name)
        mkdir $dir
        $'[package]
name = "($name)"
version.workspace = true
' | save --raw ($dir | path join Cargo.toml)
    }
    git $repo -- add Cargo.toml Cargo.lock crates scripts/project.nu | ignore
    git $repo -- commit --quiet -m fixture | ignore
    let revision = (git $repo -- rev-parse HEAD)
    let receipt = ($root | path join approval.json)
    {source_revision: $revision, version: '1.2.3', accepted_commits: [$revision], accepted_by: 'fixture', acceptance_reference: 'synthetic-only'} | to json --raw | save --raw $receipt
    let index = ($registry | path join index)
    mkdir $index
    mut packages = {}
    for name in $PUBLISH {
        let pkg = $'($name)-1.2.3'
        let dir = ($build | path join $pkg)
        mkdir $dir
        $'[package]
name = "($name)"
version = "1.2.3"
' | save --raw ($dir | path join Cargo.toml)
        {git: {sha1: $revision}, path_in_vcs: $'crates/($name)'} | to json --raw | save --raw ($dir | path join .cargo_vcs_info.json)
        let archive = ($registry | path join $'($pkg).crate')
        let tar = (do { ^tar -C $build -czf $archive $pkg } | complete)
        if $tar.exit_code != 0 { error make {msg: $'fixture tar failed: ($tar.stderr)'} }
        let digest = (open --raw $archive | hash sha256)
        $packages = ($packages | upsert $name $digest)
        let row = {name: $name, vers: '1.2.3', cksum: $digest, yanked: false, deps: [], features: {}}
        let file = ($index | path join (index-path $name))
        mkdir ($file | path dirname)
        $row | to json --raw | save --raw $file
    }
    let manifest = ($root | path join candidate.json)
    {source_revision: $revision, version: '1.2.3', packages: $packages} | to json --raw | save --raw $manifest
    {root: $root, repo: $repo, registry: $registry, third: $third, receipt: $receipt, revision: $revision, manifest: $manifest, output: ($root | path join output)}
}

def checked [f: record] {
    verify-candidate-inputs $f.receipt $f.registry $f.output $f.repo $f.revision '1.2.3' $f.manifest $f.third
}

def 'test candidate input composition: checked chain and changed archive' [] {
    let f = (fixture)
    let outcome = (try {
        let content = (checked $f)
        assert equal $content.outcome 'content-consistency-only'
        assert equal ($content.contents | length) ($PUBLISH | length)
        assert (not ($f.output | path exists -n))
        # The executable preflight must not accept an unrelated candidate version.
        let cli = (do { ^nu ($ROOT | path join scripts registry candidate_inputs.nu) --receipt $f.receipt --registry $f.registry --output $f.output --source $f.repo --revision $f.revision --manifest $f.manifest --third-party $f.third } | complete)
        assert ($cli.exit_code != 0)
        assert ($cli.stderr | str contains 'approval version is invalid or does not match')
        'tamper' | save --append --raw ($f.registry | path join 'tsubo-1.2.3.crate')
        let failure = (try { checked $f | ignore; null } catch {|err| $err.msg })
        assert ($failure != null)
        assert (not ($f.output | path exists -n))
        null
    } catch {|err| $err })
    rm -r $f.root
    if $outcome != null { error make $outcome }
}

def main [] { run-tests }

#!/usr/bin/env nu
# Read-only candidate consistency checks. Not a bump, tag, publication or CI gate.
use check_versions.nu [EXTRA_MANIFESTS]

def git-check [root: path, ...args: string] {
    let r = (do { cd $root; ^git ...$args } | complete)
    if $r.exit_code != 0 { error make {msg: $'git failed: ($args | str join " ")'} }
    $r.stdout | str trim
}

def path-packages [lock: record] {
    $lock.package | where {|p| ($p | get -o source) == null }
}

def has-version [packages: list, name: string, version: string] {
    let matches = ($packages | where {|p| $p.name == $name })
    ($matches | length) == 1 and $matches.0.version == $version
}

# Data-only portion, shared by tests and the read-only CLI. All workspace
# manifests must be supplied, not just publishable crates. Fuzz is independent.
export def verify-versions [workspace: record, members: list<record>, root_lock: record, fuzz_lock: record, fuzz_manifest: record, version: string] {
    if ($workspace.workspace.package.version? | default '') != $version { error make {msg: 'workspace package version mismatch'} }
    let names = ($members | each {|m| $m.package.name })
    if ($names | is-empty) or (($names | uniq | length) != ($names | length)) { error make {msg: 'empty or duplicate workspace packages'} }
    for member in $members {
        if $member.package.version != {workspace: true} { error make {msg: $'package does not inherit workspace version: ($member.package.name)'} }
        if not (has-version (path-packages $root_lock) $member.package.name $version) { error make {msg: $'root lock missing or stale: ($member.package.name)'} }
    }
    for entry in (($workspace.workspace.dependencies? | default {}) | transpose name spec) {
        if (($entry.spec | describe) | str starts-with 'record') and (($entry.spec | get -o path) != null) {
            let dep_name = ($entry.spec | get -o package | default $entry.name)
            let matches = ($members | where {|m| $m.package.name == $dep_name })
            if ($matches | length) != 1 { error make {msg: $'workspace path dependency is not a member: ($entry.name)'} }
            let declared = ($entry.spec | get -o version)
            if $declared != $version and not ($declared == null and ($matches.0.package | get -o publish) == false) { error make {msg: $'workspace path dependency version mismatch: ($entry.name)'} }
        }
    }
    let fuzz_path = (path-packages $fuzz_lock)
    for p in $fuzz_path {
        if $p.name in $names and $p.version != $version { error make {msg: $'fuzz lock stale: ($p.name)'} }
    }
    for dep in (($fuzz_manifest.dependencies? | default {}) | transpose name spec) {
        if (($dep.spec | describe) | str starts-with 'record') and (($dep.spec | get -o path) != null) {
            let name = ($dep.spec | get -o package | default $dep.name)
            if $name not-in $names or not (has-version $fuzz_path $name $version) { error make {msg: $'fuzz path dependency missing from lock: ($name)'} }
        }
    }
    null
}

export def check-candidate [root: path, expected_sha: string] {
    if not ($expected_sha =~ '^[0-9a-f]{40}$') { error make {msg: 'expected full 40-digit lowercase commit SHA'} }
    if (git-check $root rev-parse "--show-toplevel" | path expand) != ($root | path expand --strict) { error make {msg: 'root must be the checkout top level'} }
    if (git-check $root rev-parse HEAD) != $expected_sha { error make {msg: 'HEAD differs from expected SHA'} }
    if (git-check $root status "--porcelain" "--untracked-files=all" | is-not-empty) { error make {msg: 'checkout is dirty'} }
    for manifest in $EXTRA_MANIFESTS {
        if (open ($root | path join $manifest) | get version) != '0.5.0' { error make {msg: $'extra manifest version mismatch: ($manifest)'} }
    }
    let workspace = (open ($root | path join Cargo.toml))
    let paths = $workspace.workspace.members
    if ($paths | any {|p| ($p =~ '[*?\[\]]') or ($p | str starts-with '/') or ('..' in ($p | path split)) }) { error make {msg: 'unsupported workspace member path'} }
    let members = ($paths | each {|p| open ($root | path join $p Cargo.toml) })
    for dep in (($workspace.workspace.dependencies? | default {}) | transpose name spec) {
        if (($dep.spec | describe) | str starts-with 'record') and (($dep.spec | get -o path) != null) {
            let path = ($dep.spec.path)
            if $path not-in $paths { error make {msg: $'workspace dependency path is not a member: ($dep.name)'} }
            let manifest = (open ($root | path join $path Cargo.toml))
            if $manifest.package.name != ($dep.spec | get -o package | default $dep.name) { error make {msg: $'workspace dependency path name mismatch: ($dep.name)'} }
        }
    }
    verify-versions $workspace $members (open --raw ($root | path join Cargo.lock) | from toml) (open --raw ($root | path join fuzz Cargo.lock) | from toml) (open ($root | path join fuzz Cargo.toml)) '0.5.0'
    if (git-check $root rev-parse HEAD) != $expected_sha or (git-check $root status "--porcelain" "--untracked-files=all" | is-not-empty) { error make {msg: 'source changed during preflight'} }
    {outcome: 'local-read-only-version-check', revision: $expected_sha, version: '0.5.0', members: ($members | length)}
}

def main [--root: path, --expected-sha: string] {
    if $root == null or $expected_sha == null { error make {msg: 'required: --root <checkout> --expected-sha <full SHA>'} }
    let result = (check-candidate $root $expected_sha)
    print $'PASS ($result.outcome): ($result.members) workspace members at ($result.revision). Not locked Cargo resolution, changelog, CI, provenance, tag or publication qualification.'
}

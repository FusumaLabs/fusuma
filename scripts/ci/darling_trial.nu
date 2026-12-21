#!/usr/bin/env nu
# Manual GitHub-hosted Ubuntu trial only; this is not a native macOS gate.

const DARLING_TAG = 'v0.1.20260608'
const DARLING_SHA256 = '27469ef3932da2e91dd7fb34b70e3628a3e54b7af9fb5480051f44af35eca1fd'
const ZIG_SHA256 = '24aeeec8af16c381934a6cd7d95c807a8cb2cf7df9fa40d359aa884195c4716c'
const ZIG_URL = 'https://ziglang.org/download/0.14.1/zig-x86_64-linux-0.14.1.tar.xz'
const TARGET = 'x86_64-apple-darwin'

# This is a defense-in-depth check, not an attestation of the host. The workflow must also pin runs-on.
export def safe_runner [environment: record, os_release: string, arch: string] {
    ($environment.GITHUB_ACTIONS? == 'true') and ($environment.RUNNER_ENVIRONMENT? == 'github-hosted') and ($environment.GITHUB_EVENT_NAME? == 'workflow_dispatch') and ($environment.GITHUB_REF? == 'refs/heads/main') and ($arch == 'x86_64') and ($os_release | lines | any {|s| $s == 'ID=ubuntu' }) and ($os_release | lines | any {|s| $s == 'VERSION_ID="24.04"' })
}

def check_runner [] {
    let os_release = (open --raw /etc/os-release)
    let arch = (^uname -m | str trim)
    if not (safe_runner $env $os_release $arch) { error make {msg: 'Darling trial requires a GitHub-hosted Ubuntu 24.04 x86_64 manual run on main'} }
}

# Reject malformed JSON, foreign packages/targets, non-test artifacts, missing/duplicate executables.
export def test_executable [lines: list<string>, source: string] {
    let messages = ($lines | where {|line| $line | str starts-with '{' } | each {|line| $line | from json })
    let selected = ($messages | where {|m| ($m.reason? == 'compiler-artifact') and ($m.profile?.test? == true) and ($m.target?.name? == 'fusuma_anim') and ($m.target?.kind? == [lib]) and ($m.target?.src_path? == $source) and (($m.executable? | describe) == 'string') })
    if ($selected | length) != 1 { error make {msg: 'Expected exactly one fusuma-anim library test executable'} }
    $selected.0.executable
}

# A successful launcher or zero-test libtest is not a pass. No ignored/filtered tests are hidden.
export def result [exit_code: int, stdout: string] {
    let summaries = ($stdout | lines | parse -r '^test result: (?<outcome>ok|FAILED)\. (?<passed>[0-9]+) passed; (?<failed>[0-9]+) failed; (?<ignored>[0-9]+) ignored; (?<measured>[0-9]+) measured; (?<filtered>[0-9]+) filtered out;')
    if ($summaries | length) != 1 { return {status: FAIL, reason: 'missing or ambiguous libtest summary'} }
    let s = $summaries.0
    let pass = $exit_code == 0 and $s.outcome == 'ok' and ($s.passed | into int) > 0 and ($s.failed | into int) == 0 and ($s.ignored | into int) == 0 and ($s.measured | into int) == 0 and ($s.filtered | into int) == 0
    {status: (if $pass { 'PASS' } else { 'FAIL' }), passed: ($s.passed | into int), failed: ($s.failed | into int), ignored: ($s.ignored | into int), measured: ($s.measured | into int), filtered: ($s.filtered | into int)}
}

export def trial_receipt [revision: string, executable: string, sha256: string, code: int, stdout: string] {
    {
        schema: 'fusuma-darling-trial-v1'
        source_revision: $revision
        platform: 'Linux x86_64 running x86_64 Darwin binaries under Darling'
        crate: 'fusuma-anim'
        target: $TARGET
        executable: $executable
        executable_sha256: $sha256
        command: [darling $executable '--nocapture' '--test-threads=1']
        launcher_exit: $code
        outcome: (result $code $stdout)
        note: 'Trial only; no native macOS, arm64, Apple framework, GUI or Metal coverage.'
    }
}

# Run to files rather than pipes: darlingserver can inherit pipes and keep `complete` waiting forever.
export def --env limited [out: string, err: string, ...args: string] {
    do --env --ignore-errors { open --raw /dev/null | ^setsid timeout --kill-after=10s 120s ...$args out> $out err> $err }
    $env.LAST_EXIT_CODE
}

def checked [program: string, ...args: string] {
    let r = (^$program ...$args | complete)
    print -n -- $r.stdout
    print -e -n -- $r.stderr
    if $r.exit_code != 0 { error make {msg: $'($program) failed with exit ($r.exit_code)'} }
    $r.stdout
}

# cargo-zigbuild's version flag belongs to its top-level executable, not `cargo zigbuild`.
export def zigbuild_version [] {
    checked cargo-zigbuild '--version' | str trim
}

def 'main install' [] {
    check_runner
    mkdir target
    mkdir --fail-if-exists target/darling-trial
    let dir = ('target/darling-trial' | path expand --strict)
    let release = (checked gh api $'repos/darlinghq/darling/releases/tags/($DARLING_TAG)' | from json)
    let assets = ($release.assets | where {|a| $a.name =~ '^debs_.*\.zip$' })
    if ($assets | length) != 1 { error make {msg: 'Pinned Darling release must have exactly one debs zip'} }
    let zip = ($dir | path join 'darling-debs.zip')
    checked curl '-fL' '--retry' 3 '-o' $zip $assets.0.browser_download_url | ignore
    if (open --raw $zip | hash sha256) != $DARLING_SHA256 { error make {msg: 'Darling release hash mismatch'} }
    let debdir = ($dir | path join 'debs')
    mkdir --fail-if-exists $debdir
    checked unzip '-q' $zip '-d' $debdir | ignore
    let debs = (glob ($debdir | path join '**' '*.deb') | sort)
    if ($debs | is-empty) { error make {msg: 'Pinned Darling release has no debs'} }
    let zig = ($dir | path join 'zig.tar.xz')
    checked curl '-fL' '--retry' 3 '-o' $zig $ZIG_URL | ignore
    if (open --raw $zig | hash sha256) != $ZIG_SHA256 { error make {msg: 'Zig archive hash mismatch'} }
    let zigdir = ($dir | path join 'zig')
    mkdir --fail-if-exists $zigdir
    checked tar '-xJf' $zig '--strip-components=1' '-C' $zigdir | ignore
    # These privileged changes are allowed only after the hosted/ephemeral preflight.
    checked sudo apt-get update | ignore
    checked sudo apt-get install '-y' ...$debs | ignore
    checked sudo sysctl '-w' kernel.apparmor_restrict_unprivileged_userns=0 | ignore
    $"($zigdir)\n" | save --append $env.GITHUB_PATH
    {darling_tag: $DARLING_TAG, darling_zip_sha256: $DARLING_SHA256, zig_url: $ZIG_URL, zig_sha256: $ZIG_SHA256} | to json --indent 2 | save ($dir | path join 'install.json')
}

def 'main run' [] {
    check_runner
    let dir = ('target/darling-trial' | path expand --strict)
    let rev = (checked git rev-parse HEAD | str trim)
    if $rev != $env.GITHUB_SHA { error make {msg: 'Checked-out revision does not match workflow source'} }
    {
        source_revision: $rev
        observed_at: (date now | format date '%Y-%m-%dT%H:%M:%S%:z')
        host: (checked uname '-a' | str trim)
        rustc: (checked rustc '--version' | str trim)
        cargo: (checked cargo '--version' | str trim)
        cargo_zigbuild: (zigbuild_version)
        zig: (checked zig version | str trim)
        darling: (checked darling '--version' | str trim)
    } | to json --indent 2 | save ($dir | path join 'toolchain.json')
    let tree = (^cargo tree --locked --target $TARGET -p fusuma-anim -e normal,build,dev | complete)
    $tree.stdout | save ($dir | path join 'dependency-tree.txt')
    $tree.stderr | save ($dir | path join 'dependency-tree-errors.txt')
    let tree_lines = ($tree.stdout | lines | where {|line| not ($line | str trim | is-empty) })
    if $tree.exit_code != 0 or ($tree_lines | length) != 1 or not ($tree_lines.0 | str starts-with 'fusuma-anim v') { error make {msg: 'Trial requires exactly the dependency-free fusuma-anim target graph'} }
    let build = (with-env {CARGO_PROFILE_DEV_DEBUG: '0', CARGO_BUILD_JOBS: '2', CARGO_TARGET_DIR: ($dir | path join 'build-target')} { ^cargo zigbuild --locked --target $TARGET --tests --lib -p fusuma-anim --message-format=json | complete })
    $build.stdout | save ($dir | path join 'build.jsonl')
    $build.stderr | save ($dir | path join 'build-errors.txt')
    if $build.exit_code != 0 { error make {msg: 'Darling trial cross-build failed; compiler diagnostics are in build.jsonl'} }
    let source = ($env.PWD | path join 'crates' 'fusuma-anim' 'src' 'lib.rs')
    let executable = (test_executable ($build.stdout | lines) $source)
    if ($executable | path type) != 'file' { error make {msg: 'Cross-build test executable missing'} }
    let smoke_code = (limited ($dir | path join 'smoke.txt') ($dir | path join 'smoke-errors.txt') darling shell uname '-a')
    let smoke = (open --raw ($dir | path join 'smoke.txt'))
    if $smoke_code != 0 or not ($smoke | str contains 'Darwin') or not ($smoke | str contains 'x86_64') { error make {msg: 'Darling smoke did not report x86_64 Darwin'} }
    let code = (limited ($dir | path join 'test-stdout.txt') ($dir | path join 'test-stderr.txt') darling $executable '--nocapture' '--test-threads=1')
    let receipt = (trial_receipt $rev $executable (open --raw $executable | hash sha256) $code (open --raw ($dir | path join 'test-stdout.txt')))
    $receipt | to json --indent 2 | save ($dir | path join 'receipt.json')
    print $'Darling trial: ($receipt.outcome.status)'
    if $receipt.outcome.status != 'PASS' { error make {msg: 'Darling trial test execution failed; inspect retained logs'} }
}

def 'main shutdown' [] {
    check_runner
    if not ('target/darling-trial' | path exists) { return }
    let dir = ('target/darling-trial' | path expand --strict)
    let code = (limited ($dir | path join 'shutdown.txt') ($dir | path join 'shutdown-errors.txt') darling shutdown)
    if $code != 0 { print -e $'Darling shutdown returned ($code)' }
}

def main [] { error make {msg: 'Choose install, run, or shutdown'} }

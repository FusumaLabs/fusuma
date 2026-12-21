#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/darling_trial.nu [safe_runner test_executable result trial_receipt limited zigbuild_version]

def artifact [name: string, source: string, executable: any, is_test: bool] {
    {reason: compiler-artifact, profile: {test: $is_test}, target: {name: $name, kind: [lib], src_path: $source}, executable: $executable} | to json --raw
}

def 'test darling: zigbuild version uses top-level command and preserves failures' [] {
    let dir = (^mktemp -d | str trim | path expand --strict)
    let cargo = ($dir | path join 'cargo')
    let zigbuild = ($dir | path join 'cargo-zigbuild')
    '#!/usr/bin/env nu
exit 2
' | save $cargo
    '#!/usr/bin/env nu
def main [--version] {
    if not $version { exit 3 }
    if ($env.FAKE_ZIGBUILD_FAILURE? | default "") == "yes" { exit 19 }
    print "cargo-zigbuild 0.25.0"
}
' | save $zigbuild
    ^chmod +x $cargo $zigbuild
    let path = ($env.PATH | prepend $dir)
    let version = (with-env {PATH: $path} { zigbuild_version })
    assert equal $version 'cargo-zigbuild 0.25.0'
    let failed = (try { with-env {PATH: $path, FAKE_ZIGBUILD_FAILURE: yes} { zigbuild_version }; false } catch { true })
    assert $failed
}

def 'test darling: host and event preflight fails closed' [] {
    let good = {GITHUB_ACTIONS: 'true', RUNNER_ENVIRONMENT: github-hosted, GITHUB_EVENT_NAME: workflow_dispatch, GITHUB_REF: refs/heads/main}
    let os = "ID=ubuntu\nVERSION_ID=\"24.04\"\n"
    assert (safe_runner $good $os x86_64)
    assert (not (safe_runner ($good | upsert RUNNER_ENVIRONMENT self-hosted) $os x86_64))
    assert (not (safe_runner ($good | upsert GITHUB_REF refs/pull/1/merge) $os x86_64))
    assert (not (safe_runner ($good | upsert GITHUB_EVENT_NAME pull_request) $os x86_64))
    assert (not (safe_runner $good $os aarch64))
    assert (not (safe_runner $good 'ID=ubuntu' x86_64))
    assert (not (safe_runner {} $os x86_64))
}

def 'test darling: script subcommand runs and rejects untrusted host' [] {
    let root = ($env.CURRENT_FILE | path dirname | path join '..' '..' | path expand --strict)
    let script = ($root | path join 'scripts' 'ci' 'darling_trial.nu')
    let run = (with-env {GITHUB_ACTIONS: 'false', RUNNER_ENVIRONMENT: self-hosted} { ^nu $script install | complete })
    assert ($run.exit_code != 0)
    let no_subcommand = (^nu $script | complete)
    assert ($no_subcommand.exit_code != 0)
}

def 'test darling: exact single build artifact only' [] {
    let src = '/work/crates/fusuma-anim/src/lib.rs'
    let good = (artifact fusuma_anim $src '/work/target/test' true)
    assert equal (test_executable ['progress' $good] $src) '/work/target/test'
    assert (try { test_executable [] $src; false } catch { true })
    assert (try { test_executable [$good $good] $src; false } catch { true })
    assert (try { test_executable [(artifact fusuma_anim '/wrong/lib.rs' '/tmp/test' true)] $src; false } catch { true })
    assert (try { test_executable [(artifact fusuma_anim $src null true)] $src; false } catch { true })
    assert (try { test_executable [(artifact fusuma_anim $src '/tmp/test' false)] $src; false } catch { true })
    assert (try { test_executable [(artifact other $src '/tmp/test' true)] $src; false } catch { true })
    assert (try { test_executable ['{broken'] $src; false } catch { true })
}

def 'test darling: result rejects zero ignored filtered duplicate and nonzero' [] {
    let ok = 'test result: ok. 107 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.1s'
    assert equal (result 0 $ok | get status) PASS
    assert equal (result 1 $ok | get status) FAIL
    assert equal (result 0 '' | get status) FAIL
    assert equal (result 0 $"($ok)\n($ok)" | get status) FAIL
    assert equal (result 0 ($ok | str replace '107 passed' '0 passed') | get status) FAIL
    assert equal (result 0 ($ok | str replace '0 ignored' '1 ignored') | get status) FAIL
    assert equal (result 0 ($ok | str replace '0 filtered' '1 filtered') | get status) FAIL
    assert equal (result 0 ($ok | str replace '0 failed' '1 failed') | get status) FAIL
    assert equal (result 0 ($ok | str replace '0 measured' '1 measured') | get status) FAIL
}

def 'test darling: receipt roundtrip distinguishes pass and failure' [] {
    let ok = 'test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1s'
    let dir = (^mktemp -d | str trim | path expand --strict)
    let r = (trial_receipt 'abc' '/test' 'hash' 0 $ok)
    $r | to json --indent 2 | save ($dir | path join 'receipt.json')
    let stored = (open ($dir | path join 'receipt.json'))
    assert equal $stored.schema 'fusuma-darling-trial-v1'
    assert equal $stored.outcome.status PASS
    assert equal $stored.outcome.passed 3
    assert equal $stored.target x86_64-apple-darwin
    assert ($stored.note | str contains 'no native macOS')
    assert equal (trial_receipt 'abc' '/test' 'hash' 124 $ok | get outcome.status) FAIL
}

def 'test darling: launcher exit and redirected output remain visible' [] {
    let dir = (^mktemp -d | str trim | path expand --strict)
    let fake = ($dir | path join 'setsid')
    '#!/usr/bin/env nu
print "fake launcher stdout"
print -e "fake launcher stderr"
exit 9
' | save $fake
    ^chmod +x $fake
    let out = ($dir | path join 'out.txt')
    let err = ($dir | path join 'err.txt')
    let code = (with-env {PATH: ($env.PATH | prepend $dir)} { limited $out $err darling })
    assert equal $code 9
    assert ((open --raw $out) | str contains 'fake launcher stdout')
    assert ((open --raw $err) | str contains 'fake launcher stderr')
}

def 'test darling: hosted GitHub and disabled Gitea have matching bounded steps' [] {
    let root = ($env.CURRENT_FILE | path dirname | path join '..' '..' | path expand --strict)
    let gh = (open ($root | path join '.github' 'workflows' 'darling-trial.yml'))
    let gt = (open ($root | path join '.gitea' 'workflows' 'darling-trial.yml'))
    assert equal ($gh.on | columns) [workflow_dispatch]
    assert equal ($gt.on | columns) [workflow_dispatch]
    assert equal $gh.jobs.trial.runs-on ubuntu-24.04
    assert equal $gt.jobs.trial.runs-on ubuntu-24.04
    assert equal $gh.jobs.trial.if "${{ github.ref == 'refs/heads/main' }}"
    assert equal $gt.jobs.trial.if '${{ false }}'
    assert equal $gh.jobs.trial.continue-on-error true
    assert equal ($gh.jobs.trial.steps | each {|step| $step.run? | default '' }) ($gt.jobs.trial.steps | each {|step| $step.run? | default '' })
    let rendered = open --raw ($root | path join '.github' 'workflows' 'darling-trial.yml')
    assert (not ($rendered | str contains 'self-hosted'))
    assert (not ($rendered | str contains 'docker'))
}

def main [] { run-tests }

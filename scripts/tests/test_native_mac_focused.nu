#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/native_mac_focused.nu [safe_runner test_result receipt]

const TEST_PATH = path self
const REVISION = '1234567890123456789012345678901234567890'
const SUMMARY = 'test result: ok. 107 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.1s'

def good_env [] {
    {GITHUB_ACTIONS: 'true', RUNNER_ENVIRONMENT: github-hosted, GITHUB_EVENT_NAME: workflow_dispatch, GITHUB_REF: refs/heads/main, RUNNER_OS: macOS, GITHUB_SHA: $REVISION}
}

def 'test native Mac: host and exact source fail closed' [] {
    let good = (good_env)
    assert (safe_runner $good Darwin arm64 aarch64-apple-darwin $REVISION)
    for environment in [($good | upsert GITHUB_REF refs/heads/topic) ($good | upsert GITHUB_EVENT_NAME pull_request) ($good | upsert RUNNER_ENVIRONMENT self-hosted) ($good | upsert GITHUB_SHA other)] {
        assert (not (safe_runner $environment Darwin arm64 aarch64-apple-darwin $REVISION))
    }
    assert (not (safe_runner $good Linux arm64 aarch64-apple-darwin $REVISION))
    assert (not (safe_runner $good Darwin x86_64 aarch64-apple-darwin $REVISION))
    assert (not (safe_runner $good Darwin arm64 x86_64-apple-darwin $REVISION))
}

def 'test native Mac: only a complete unfiltered passing run passes' [] {
    assert equal (test_result 0 $SUMMARY).status PASS
    for sample in [($SUMMARY | str replace '107 passed' '0 passed') ($SUMMARY | str replace '0 ignored' '1 ignored') ($SUMMARY | str replace '0 filtered' '1 filtered') ($SUMMARY | str replace '0 measured' '1 measured') ($SUMMARY | str replace '0 failed' '1 failed') '' ([$SUMMARY $SUMMARY] | str join (char nl))] {
        assert equal (test_result 0 $sample).status FAIL
    }
    assert equal (test_result 19 $SUMMARY).status FAIL
    let r = (receipt $REVISION 'os=Darwin; arch=arm64' rustc cargo '123' '1' 0 $SUMMARY)
    assert equal $r.evidence_kind 'github-hosted-macos-arm64-cpu-test'
    assert equal $r.outcome.passed 107
}

# Exercise the real entry point using PATH-isolated fake tools; no Cargo build occurs.
def fixture [mode: string] {
    let dir = (^mktemp -d | str trim | path expand --strict)
    let bin = ($dir | path join 'bin')
    let workspace = ($dir | path join 'work')
    mkdir $bin $workspace
    '#!/bin/sh
case "$*" in
  "rev-parse HEAD") echo 1234567890123456789012345678901234567890;;
  "status --porcelain --untracked-files=no") :;;
  *) exit 88;;
esac
' | save ($bin | path join git)
    '#!/bin/sh
case "$1" in -s) echo Darwin;; -m) echo arm64;; *) exit 88;; esac
' | save ($bin | path join uname)
    '#!/bin/sh
if [ "$1" = "-vV" ]; then echo "rustc 1.90.0"; echo "host: aarch64-apple-darwin"; if [ "$FAKE_TEST_MODE" = "wrong-rust" ]; then echo "release: 1.91.0"; else echo "release: 1.90.0"; fi; else exit 88; fi
' | save ($bin | path join rustc)
    '#!/bin/sh
if [ "$1" = "--version" ]; then if [ "$FAKE_TEST_MODE" = "wrong-cargo" ]; then echo "cargo 1.91.0"; else echo "cargo 1.90.0"; fi; exit 0; fi
if [ "$*" != "test --locked -p fusuma-anim --lib --target aarch64-apple-darwin -- --nocapture --test-threads=1" ]; then exit 88; fi
if [ "$FAKE_TEST_MODE" = "ignored" ]; then echo "test result: ok. 106 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.1s"; exit 0; fi
echo "test result: ok. 107 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.1s"
if [ "$FAKE_TEST_MODE" = "fail" ]; then exit 19; fi
' | save ($bin | path join cargo)
    ^chmod +x ($bin | path join git) ($bin | path join uname) ($bin | path join rustc) ($bin | path join cargo)
    if $mode == 'runner' {
        mkdir ($workspace | path join '.cargo')
        '[target.aarch64-apple-darwin]
runner = "custom-runner"
' | save ($workspace | path join '.cargo' 'config.toml')
    }
    let script = ($TEST_PATH | path dirname | path join '..' 'ci' 'native_mac_focused.nu' | path expand --strict)
    let environment = (good_env | merge {GITHUB_WORKSPACE: $workspace, GITHUB_RUN_ID: '123', GITHUB_RUN_ATTEMPT: '1', CARGO_HOME: ($dir | path join 'cargo-home'), PATH: ($env.PATH | prepend $bin), FAKE_TEST_MODE: $mode})
    let output = (with-env $environment { ^nu $script | complete })
    {output: $output, workspace: $workspace}
}

def 'test native Mac: entry point retains pass and rejects failed or skipped tests' [] {
    let pass = (fixture pass)
    assert equal $pass.output.exit_code 0
    let saved = (open ($pass.workspace | path join target native-mac-focused receipt.json))
    assert equal $saved.outcome.status PASS
    for mode in [fail ignored] {
        let run = (fixture $mode)
        assert ($run.output.exit_code != 0)
        let saved = (open ($run.workspace | path join target native-mac-focused receipt.json))
        assert equal $saved.outcome.status FAIL
    }
    for mode in [runner wrong-rust wrong-cargo] {
        let run = (fixture $mode)
        assert ($run.output.exit_code != 0)
        let reason = (if $mode == 'runner' { 'Cargo runner is not allowed' } else { 'pinned 1.90.0 release' })
        assert ($run.output.stderr | str contains $reason)
        assert (not (($run.workspace | path join target native-mac-focused receipt.json) | path exists))
    }
}

def 'test native Mac: workflow pins hosted route and disables Gitea' [] {
    let root = ($TEST_PATH | path dirname | path dirname | path dirname)
    let gh = (open ($root | path join '.github' workflows native-mac-focused.yml))
    let gt = (open ($root | path join '.gitea' workflows native-mac-focused.yml))
    assert equal $gh.jobs.focused.runs-on macos-15
    assert equal $gh.jobs.focused.if "${{ github.event_name == 'workflow_dispatch' && github.ref == 'refs/heads/main' }}"
    assert equal $gt.jobs.focused.if '${{ false }}'
    assert equal ($gh.jobs.focused.steps | each {|step| $step.run? | default '' }) ($gt.jobs.focused.steps | each {|step| $step.run? | default '' })
    assert equal $gh.jobs.focused.steps.0.with.ref '${{ github.sha }}'
    for workflow in [$gh $gt] {
        assert equal $workflow.jobs.focused.steps.2.uses 'dtolnay/rust-toolchain@master'
        assert equal $workflow.jobs.focused.steps.2.with.toolchain '1.90.0'
    }
    assert equal ($gh.jobs.focused.continue-on-error? | default false) false
}

def main [] { run-tests }

#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/release_native_matrix.nu [check-native-matrix]

const SHA = '0123456789abcdef0123456789abcdef01234567'

def step [name: string] { {name: $name, status: 'completed', conclusion: 'success'} }
def job [name: string] {
    {databaseId: 456, name: $name, status: 'completed', conclusion: 'success', steps: [(step 'cargo test --workspace') (step 'fusuma-doctor runs on this system')]}
}
def good [] {
    {databaseId: 123, attempt: 1, workflowName: 'CI', event: 'workflow_dispatch', headSha: $SHA, status: 'completed', conclusion: 'success', jobs: [(job 'test (macos-latest)') (job 'test (windows-latest)') (job 'test (macos-darling-x86-64)')]}
}
def 'test native matrix: exact dispatch and required native steps accepted' [] {
    let r = (check-native-matrix (good) $SHA)
    assert equal $r.revision $SHA
    assert equal $r.run_id 123
    assert equal $r.native_job_id 456
}
def 'test native matrix: stale malformed and wrong run rejected' [] {
    let r = (good)
    for bad in [($r | upsert headSha ('f' | fill -w 40 -c 'f')) ($r | upsert workflowName 'Release') ($r | upsert event 'push') ($r | upsert status 'in_progress') ($r | upsert conclusion 'failure') ($r | upsert databaseId 0) ($r | upsert attempt 0) ($r | upsert jobs {}) ($r | reject headSha)] {
        assert error {|| check-native-matrix $bad $SHA }
    }
    assert error {|| check-native-matrix $r 'abc' }
}
def 'test native matrix: Darling and skipped native never qualify' [] {
    let r = (good)
    let darling = (job 'test (macos-darling-x86-64)')
    let mac = (job 'test (macos-latest)')
    for jobs in [[$darling] [($mac | upsert conclusion 'skipped')] [($mac | upsert status 'in_progress')] [$mac $mac] [($mac | reject steps)] [($mac | upsert databaseId 0)] [($mac | upsert steps {})]] {
        assert error {|| check-native-matrix ($r | upsert jobs $jobs) $SHA }
    }
}
def 'test native matrix: missing skipped and duplicate native steps rejected' [] {
    let r = (good)
    let mac = (job 'test (macos-latest)')
    for steps in [[] [(step 'cargo test --workspace')] [((step 'cargo test --workspace') | upsert conclusion 'skipped') (step 'fusuma-doctor runs on this system')] [(step 'cargo test --workspace') (step 'cargo test --workspace') (step 'fusuma-doctor runs on this system')] [(step 'cargo test --workspace') ((step 'fusuma-doctor runs on this system') | upsert status 'in_progress')]] {
        assert error {|| check-native-matrix ($r | upsert jobs [($mac | upsert steps $steps)]) $SHA }
    }
}

def 'test native matrix: workflow native names and dispatch match guard' [] {
    let root = ($env.CURRENT_FILE | path dirname | path join '..' '..')
    let ci = (open ($root | path join .github workflows ci.yml))
    assert equal $ci.name CI
    assert equal $ci.jobs.test.name 'test (${{ matrix.os }})'
    assert ($ci.jobs.test.strategy.matrix.os | str contains '"macos-latest"')
    assert ($ci.jobs.test.strategy.matrix.os | str contains 'inputs.full_matrix')
    assert equal ($ci.jobs.test.steps | each {|step| $step.name? | default '' } | last 2) ['cargo test --workspace' 'fusuma-doctor runs on this system']
}

def 'test native matrix: CLI reads synthetic JSON and rejects stale SHA' [] {
    let result = (do { ^mktemp -d } | complete)
    assert equal $result.exit_code 0
    let dir = ($result.stdout | str trim)
    let file = ($dir | path join 'snapshot.json')
    good | to json --indent 2 | save $file
    let script = ($env.CURRENT_FILE | path dirname | path join '..' ci release_native_matrix.nu)
    let accepted = (do { ^nu --no-config-file $script $file --expected-sha $SHA } | complete)
    assert equal $accepted.exit_code 0
    assert equal (($accepted.stdout | from json).outcome) 'native-matrix-snapshot-consistent'
    assert ($accepted.stderr | str contains 'not authenticated')
    let rejected = (do { ^nu --no-config-file $script $file --expected-sha ('f' | fill -w 40 -c 'f') } | complete)
    assert ($rejected.exit_code != 0)
    rm -r $dir
}

def main [] { run-tests }

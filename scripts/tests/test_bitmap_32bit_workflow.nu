#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/bitmap_32bit_locked.nu [lock_command outside_worktree]

def root [] { $env.CURRENT_FILE | path dirname | path join ".." ".." }

def "test bitmap workflow: both hosts require manual dispatch and dedicated runner" [] {
    for host in [.github .gitea] {
        let wf = open (root | path join $host workflows bitmap-i686.yml)
        assert equal ($wf.on | columns) [workflow_dispatch]
        assert equal ($wf.permissions.contents) read
        assert equal ($wf.concurrency.group) bitmap-i686
        assert equal ($wf.concurrency.cancel-in-progress) false
        assert equal ($wf.jobs | columns) [bitmap-i686]
        let job = $wf.jobs.bitmap-i686
        assert equal $job.timeout-minutes 120
        assert equal ($job | get runs-on) fusuma-i686-offline
        assert equal ($job.steps | length) 2
        assert equal ($job.steps.0.with.clean) false
        assert equal ($job.steps.0.with.persist-credentials) false
        assert equal ($job.steps.1.run) "nu scripts/ci/bitmap_32bit_locked.nu /var/tmp/fusuma-eng13"
        let checkout = if $host == ".github" { "actions/checkout@v7" } else { "actions/checkout@v4" }
        assert equal $job.steps.0.uses $checkout
    }
}

def "test bitmap workflow: custom runner label is declared to actionlint" [] {
    let config = open (root | path join .github actionlint.yaml)
    assert equal $config.self-hosted-runner.labels [fusuma-i686-offline]
}

def "test bitmap workflow: lock is exclusive nonblocking and scratch cannot be in worktree" [] {
    assert equal (lock_command "/var/tmp/fusuma-eng13") [flock -xn /var/tmp/fusuma-eng13/bitmap-i686.lock nu scripts/ci/bitmap_32bit_mutation.nu /var/tmp/fusuma-eng13]
    assert not (outside_worktree "/repo" "/repo")
    assert not (outside_worktree "/repo/nested" "/repo")
    assert (outside_worktree "/repo-other" "/repo")
    assert (outside_worktree "/var/tmp/fusuma-eng13" "/repo")
}

def main [] { run-tests }

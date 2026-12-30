#!/usr/bin/env nu
# Offline, caller-supplied gh run view snapshot consistency only. Not a CI attestation.

export def check-native-matrix [run: record, expected_sha: string] {
    if not ($expected_sha =~ '^[0-9a-f]{40}$') { error make {msg: 'expected full lowercase commit SHA'} }
    if ($run.headSha? | default '') != $expected_sha { error make {msg: 'run SHA differs from candidate'} }
    if ($run.workflowName? | default '') != 'CI' or ($run.event? | default '') != 'workflow_dispatch' { error make {msg: 'expected CI workflow_dispatch snapshot'} }
    if ($run.status? | default '') != 'completed' or ($run.conclusion? | default '') != 'success' { error make {msg: 'workflow run is not completed successfully'} }
    let run_id = ($run.databaseId? | default 0)
    let attempt = ($run.attempt? | default 0)
    if ($run_id | describe) != 'int' or $run_id <= 0 or ($attempt | describe) != 'int' or $attempt <= 0 { error make {msg: 'invalid run id or attempt'} }
    let jobs = ($run.jobs? | default [])
    if ($jobs | describe -d | get type) != 'list' { error make {msg: 'jobs must be a list'} }
    let native = ($jobs | where {|j| ($j.name? | default '') == 'test (macos-latest)' })
    if ($native | length) != 1 { error make {msg: 'expected one native macOS matrix job'} }
    let job = $native.0
    let job_id = ($job.databaseId? | default 0)
    if ($job_id | describe) != 'int' or $job_id <= 0 or ($job.status? | default '') != 'completed' or ($job.conclusion? | default '') != 'success' { error make {msg: 'native macOS job did not complete successfully'} }
    let steps = ($job.steps? | default [])
    if ($steps | describe -d | get type) != 'list' { error make {msg: 'native macOS steps must be a list'} }
    for name in ['cargo test --workspace' 'fusuma-doctor runs on this system'] {
        let matches = ($steps | where {|s| ($s.name? | default '') == $name })
        if ($matches | length) != 1 { error make {msg: $'missing or duplicate native step: ($name)'} }
        let step = $matches.0
        if ($step.status? | default '') != 'completed' or ($step.conclusion? | default '') != 'success' { error make {msg: $'native step not successful: ($name)'} }
    }
    {revision: $expected_sha, run_id: $run_id, attempt: $attempt, native_job_id: $job_id, outcome: 'native-matrix-snapshot-consistent'}
}

def main [snapshot: path, --expected-sha: string] {
    if $expected_sha == null { error make {msg: 'required: --expected-sha <full SHA>'} }
    let run = (open --raw $snapshot | from json)
    let result = (check-native-matrix $run $expected_sha)
    print ($result | to json --indent 2)
    print --stderr 'Caller-supplied JSON only; not authenticated CI, proof of dispatch inputs, native host provenance, or release qualification.'
}

#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/gpu_oracle_receipt.nu [classify adapter-matches]

def paths [] {
    let source = ($env.CURRENT_FILE | path dirname | path expand --strict)
    let scratch = (^mktemp -d | str trim | path expand --strict)
    {
        binary: ($source | path join 'fixtures' 'fake_gpu_oracle.nu')
        runner: ($source | path join '..' 'ci' 'gpu_oracle_receipt.nu' | path expand --strict)
        scratch: $scratch
    }
}

def run-case [p: record, name: string, case: string, ...args: string] {
    with-env {FAKE_ORACLE_CASE: $case} {
        ^nu $p.runner $p.binary ($p.scratch | path join $name) ...$args | complete
    }
}

def 'test receipt: real disk pass and sweep provenance' [] {
    let p = paths
    let run = (run-case $p one pass '--required')
    assert equal $run.exit_code 0
    let r = (open ($p.scratch | path join 'one' 'receipt.json'))
    assert equal $r.schema 'fusuma-gpu-oracle-receipt-v1'
    assert equal $r.status 'PASS'
    assert equal $r.scope 'translucent-alpha'
    assert equal $r.required_adapter true
    assert equal $r.exit_code 0
    assert ($r.stderr | str contains 'FUSUMA_ORACLE_ADAPTER_SUMIE=AdapterInfo')
    assert ($r.stderr | str contains 'FUSUMA_ORACLE_ADAPTER_VELLO=AdapterInfo')
    assert equal ($r.adapter_lines | length) 2
    assert ($r.stdout | str contains 'fake oracle stdout')
    assert equal $r.executable_sha256 (open --raw $p.binary | hash sha256)
    assert ('--exact' in $r.command)
    assert (not ('--ignored' in $r.command))
    let sweep = (run-case $p two pass '--sweep')
    assert equal $sweep.exit_code 0
    let r2 = (open ($p.scratch | path join 'two' 'receipt.json'))
    assert equal $r2.scope 'gallery-sweep'
    assert ('--ignored' in $r2.command)
    assert ('sumie_on_the_gpu_against_vello_on_the_gpu' in $r2.command)
}

def 'test receipt: skip and required adapter missing' [] {
    let p = paths
    for case in [skip partial-skip] {
        let result = (run-case $p $case $case)
        assert equal $result.exit_code 0
        assert equal (open ($p.scratch | path join $case 'receipt.json') | get status) 'SKIP'
        let required = (run-case $p $'required-($case)' $case '--required')
        assert ($required.exit_code != 0)
        assert equal (open ($p.scratch | path join $'required-($case)' 'receipt.json') | get status) 'FAIL'
    }
    let env_required = (with-env {FAKE_ORACLE_CASE: 'skip', SUMIE_GPU_REQUIRED: ''} {
        ^nu $p.runner $p.binary ($p.scratch | path join 'env-required') | complete
    })
    assert ($env_required.exit_code != 0)
    assert equal (open ($p.scratch | path join 'env-required' 'receipt.json') | get required_adapter) true
}

def 'test receipt: nonzero malformed duplicate or absent markers fail' [] {
    let p = paths
    for case in [nonzero missing no-adapter malformed duplicate duplicate-adapter impossible-skip stdout-marker different-device] {
        let result = (run-case $p $case $case)
        assert ($result.exit_code != 0)
        let r = (open ($p.scratch | path join $case 'receipt.json'))
        assert equal $r.status 'FAIL'
        if $case == 'nonzero' { assert equal $r.exit_code 23 }
    }
    assert equal (classify 0 'FUSUMA_ORACLE_RESULT=PASS' false) 'FAIL'
    assert equal (classify 0 'FUSUMA_ORACLE_RESULT=UNKNOWN' false) 'FAIL'
    assert equal (classify 0 "FUSUMA_ORACLE_RESULT=SKIP\n FUSUMA_ORACLE_RESULT=SKIP" false) 'FAIL'
}

def 'test receipt: create new never overwrites and rejects aliases' [] {
    let p = paths
    assert equal (run-case $p existing pass).exit_code 0
    let prior = (open --raw ($p.scratch | path join 'existing' 'receipt.json'))
    assert ((run-case $p existing nonzero).exit_code != 0)
    assert equal (open --raw ($p.scratch | path join 'existing' 'receipt.json')) $prior
    ^ln -s $p.scratch ($p.scratch | path join 'link')
    let bad = (with-env {FAKE_ORACLE_CASE: 'pass'} {
        ^nu $p.runner $p.binary ($p.scratch | path join 'link' 'other') | complete
    })
    assert ($bad.exit_code != 0)
    assert (not (($p.scratch | path join 'other') | path exists))
    let dot = (with-env {FAKE_ORACLE_CASE: 'pass'} {
        ^nu $p.runner $p.binary $'($p.scratch)/./dot' | complete
    })
    assert ($dot.exit_code != 0)
    ^ln -s $p.binary ($p.scratch | path join 'binary-link')
    let binary_alias = (with-env {FAKE_ORACLE_CASE: 'pass'} {
        ^nu $p.runner ($p.scratch | path join 'binary-link') ($p.scratch | path join 'bad-binary') | complete
    })
    assert ($binary_alias.exit_code != 0)
    assert (not (($p.scratch | path join 'bad-binary') | path exists))
    let nonexec = ($p.scratch | path join 'not-executable')
    'not an executable' | save $nonexec
    let launch = (^nu $p.runner $nonexec ($p.scratch | path join 'launch-error') | complete)
    assert ($launch.exit_code != 0)
    let record = (open ($p.scratch | path join 'launch-error' 'receipt.json'))
    assert equal $record.status 'FAIL'
    assert equal $record.exit_code (-1)
}

def 'test receipt: expected adapter must match and summaries distinguish pass and skip' [] {
    let p = paths
    let summary = ($p.scratch | path join 'summary')
    '' | save $summary
    let options = ['--required' '--expect-backend' 'Vulkan' '--expect-device-type' 'Cpu' '--expect-name' 'llvmpipe']
    let good = (with-env {GITHUB_STEP_SUMMARY: $summary} { run-case $p exact pass ...$options })
    assert equal $good.exit_code 0
    let r = (open ($p.scratch | path join 'exact' 'receipt.json'))
    assert equal $r.expected_adapter {backend: Vulkan, device_type: Cpu, name: llvmpipe, matched: true}
    let wrong = (run-case $p wrong pass '--required' '--expect-backend' 'Metal' '--expect-device-type' 'Cpu' '--expect-name' 'llvmpipe')
    assert ($wrong.exit_code != 0)
    assert equal (open ($p.scratch | path join 'wrong' 'receipt.json') | get status) 'FAIL'
    assert ((run-case $p partial pass '--required' '--expect-backend' 'Vulkan').exit_code != 0)
    assert ((run-case $p optional pass '--expect-backend' 'Vulkan' '--expect-device-type' 'Cpu' '--expect-name' 'llvmpipe').exit_code != 0)
    assert equal (with-env {GITHUB_STEP_SUMMARY: $summary} { run-case $p skipped skip }).exit_code 0
    assert ((open --raw $summary) | str contains 'GPU oracle: PASS')
    assert ((open --raw $summary) | str contains 'GPU oracle: SKIP')
    let line = 'FUSUMA_ORACLE_ADAPTER_SUMIE=AdapterInfo { name: "llvmpipe", device_type: Cpu, driver: "Mesa", driver_info: "fake", backend: Vulkan }'
    assert (adapter-matches $line SUMIE Vulkan Cpu llvmpipe)
    assert (not (adapter-matches $line VELLO Vulkan Cpu llvmpipe))
    assert (not (adapter-matches $'($line), backend: Metal' SUMIE Vulkan Cpu llvmpipe))
}

def --env main [] {
    hide-env -i SUMIE_GPU_REQUIRED
    hide-env -i GITHUB_STEP_SUMMARY
    run-tests
}

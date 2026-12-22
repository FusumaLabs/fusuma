#!/usr/bin/env nu
use std/assert
use ../bench/gpu_tail.nu [parse-run parse-parity validate-parity summary validate-pair validate-manifest validate-preflight]

def fixture [] {
    let rows = (0..<100 | each {|i| $"Q9_SAMPLE\t($i)\t(($i + 1) * 10)\t1\t2\t3\t4\t5\t6\t7" })
    (["libtest header" "Q9_META\t1\tq9-text-path-v1\t640\t360\t40\t100\tMetal\t1\t2\tIntegratedGpu\t61\t62\t63" "Q9_CHECK\t0123456789abcdef\tfedcba9876543210"] | append $rows | str join "\n")
}

def rejects [f: closure] {
    let rejected = (try { do $f; false } catch { true })
    assert $rejected
}

def main [] {
    let raw = (fixture)
    let run = (parse-run $raw 100)
    assert equal ($run.samples | length) 100
    assert equal (summary $run.samples) {count: 100, median_ns: 500, p95_ns: 950, p99_ns: 990, max_ns: 1000}
    validate-pair $run $run
    let parity = 'Q9_PARITY	1	Metal	1	2	IntegratedGpu	61	62	63	1	96	0123456789abcdef	fedcba9876543210'
    let matched = (parse-parity $parity)
    assert equal $matched.phases 96
    assert equal $matched.exact_blend true
    validate-parity $matched $run
    rejects { validate-parity (parse-parity ($parity | str replace 'Metal' 'Vulkan')) $run }
    rejects { parse-parity '' | ignore }
    rejects { parse-parity $"($parity)\n($parity)" | ignore }
    rejects { parse-parity ($parity | str replace "\t96\t" "\t95\t") | ignore }
    rejects { parse-parity ($parity | str replace "\t61\t" "\tff\t") | ignore }
    rejects { parse-parity ($parity | str replace 'fedcba9876543210' 'invalid') | ignore }
    rejects { parse-run ($raw | str replace "Q9_SAMPLE\t5\t60" "Q9_SAMPLE\t4\t60") 100 | ignore }
    rejects { parse-run ($raw | str replace "Q9_SAMPLE\t7\t80" "Q9_SAMPLE\t7\t0") 100 | ignore }
    rejects { parse-run ($raw | str replace "Q9_META\t1" "Q9_META\t2") 100 | ignore }
    rejects { parse-run ($raw | str replace "Q9_CHECK\t0123456789abcdef" "Q9_CHECK\tinvalid") 100 | ignore }
    rejects { parse-run $"($raw)\nQ9_UNKNOWN\t1" 100 | ignore }
    rejects { parse-run $raw 101 | ignore }
    let other_adapter = (parse-run ($raw | str replace "Metal\t1\t2" "Vulkan\t1\t2") 100)
    rejects { validate-pair $run $other_adapter }
    let other_image = (parse-run ($raw | str replace 'fedcba9876543210' 'fedcba9876543211') 100)
    rejects { validate-pair $run $other_image }
    let fingerprint = {head: 'abc', lock_sha256: 'def', fixture_sha256: '123', executable_sha256: '456'}
    let manifest = {schema: 1, source_commit: 'abc', lock_sha256: 'def', fixture_sha256: '123', executable_sha256: '456', rustc_vv: 'toolchain', source_clean: true, command: 'cargo test --locked --offline --release -p sumie --features gpu-profile --test gpu_tail --no-run'}
    validate-manifest $manifest $fingerprint 'toolchain'
    rejects { validate-manifest ($manifest | upsert executable_sha256 'bad') $fingerprint 'toolchain' }
    rejects { validate-manifest ($manifest | upsert source_clean false) $fingerprint 'toolchain' }
    rejects { validate-manifest $manifest $fingerprint 'wrong toolchain' }
    let conditions = {schema: 1, on_ac_power: true, no_competing_builds: true, external_guard_running: true, external_guard_description: 'supervised process-tree stop', load_samples: [{at: '2026-01-01T00:00:00Z', load_1m: 1.0}, {at: '2026-01-01T00:00:30Z', load_1m: 2.0}, {at: '2026-01-01T00:01:00Z', load_1m: 0.9}]}
    let now = ('2026-01-01T00:02:00Z' | into datetime)
    validate-preflight $conditions $now
    rejects { validate-preflight ($conditions | upsert on_ac_power false) $now }
    rejects { validate-preflight ($conditions | upsert load_samples.1.load_1m 2.1) $now }
    rejects { validate-preflight ($conditions | upsert load_samples.1.at '2026-01-01T00:00:29Z') $now }
    rejects { validate-preflight $conditions ('2026-01-01T00:03:01Z' | into datetime) }
    print 'Q9 protocol, comparison, provenance and preflight tests: pass'
}

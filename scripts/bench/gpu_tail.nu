#!/usr/bin/env nu
# Controlled, offscreen, paired Sumie GPU fixture. No build is performed.

const SCRIPT = (path self)

def fail [s: string] { error make {msg: $"Q9: ($s)"} }

def natural [s: string, label: string] {
    if $s !~ '^\d+$' { fail $"($label): expected nonnegative integer" }
    let n = (try { $s | into int } catch { fail $"($label): integer overflow" })
    if $n < 0 { fail $"($label): negative" }
    $n
}

# Validate the complete test-process protocol; ignore unrelated libtest chatter.
export def parse-run [output: string, frames: int] {
    let records = ($output | lines | where {|x| $x | str starts-with 'Q9_' } | each {|x| $x | split row (char tab) })
    let m = ($records | where {|r| $r.0 == 'Q9_META' })
    let c = ($records | where {|r| $r.0 == 'Q9_CHECK' })
    let s = ($records | where {|r| $r.0 == 'Q9_SAMPLE' })
    if (($m | length) != 1) or (($c | length) != 1) or (($s | length) != $frames) or (($records | length) != ($frames + 2)) { fail 'missing, duplicate or unknown records' }
    let meta = $m.0
    if (($meta | length) != 14) or (($meta | first 6) != ["Q9_META" "1" "q9-text-path-v1" "640" "360" "40"]) or ((natural $meta.6 'frames') != $frames) { fail 'fixture or metadata mismatch' }
    if ($meta.7 | is-empty) or ($meta.10 | is-empty) { fail 'adapter identity absent' }
    for i in [8 9] { natural ($meta | get $i) 'adapter id' | ignore }
    for i in [11 12 13] { if (($meta | get $i) !~ '^([0-9a-f]{2})*$') { fail 'adapter string encoding' } }
    let checks = $c.0
    if (($checks | length) != 3) or ($checks.1 !~ '^[0-9a-f]{16}$') or ($checks.2 !~ '^[0-9a-f]{16}$') { fail 'image checksum record' }
    mut samples = []
    for entry in ($s | enumerate) {
        let fields = $entry.item
        if ($fields | length) != 10 { fail 'sample field count' }
        if (natural $fields.1 'sample index') != $entry.index { fail 'sample index order' }
        let v = ($fields | skip 2 | each {|x| natural $x 'sample value' })
        if $v.0 == 0 { fail 'zero duration' }
        $samples = ($samples | append {ns: $v.0, path_hits: $v.1, path_misses: $v.2, glyph_hits: $v.3, glyph_misses: $v.4, atlas_rotations: $v.5, staged_bytes: $v.6, draw_submits: $v.7})
    }
    {meta: $meta, checks: ($checks | skip 1), samples: $samples}
}

# Required untimed CPU/GPU parity on all 96 phases, from the same binary as timing.
export def parse-parity [output: string] {
    let records = ($output | lines | where {|x| $x | str starts-with 'Q9_' } | each {|x| $x | split row (char tab) })
    if ($records | length) != 1 { fail 'missing or duplicate parity record' }
    let p = $records.0
    if ($p | length) != 13 or $p.0 != 'Q9_PARITY' or $p.1 != '1' or $p.2 == '' or $p.5 == '' or $p.6 == '' or $p.9 not-in ['0' '1'] or $p.10 != '96' { fail 'parity metadata' }
    for i in [3 4] { natural ($p | get $i) 'parity adapter id' | ignore }
    for i in [6 7 8] {
        let value = ($p | get $i)
        if $value !~ '^([0-9a-f]{2})*$' or (try { ($value | decode hex | decode utf-8 | encode utf-8 | encode hex | str lowercase) != $value } catch { true }) { fail 'parity adapter encoding' }
    }
    for i in [11 12] { if (($p | get $i) !~ '^[0-9a-f]{16}$') { fail 'parity checksum encoding' } }
    {adapter: ($p | skip 2 | first 7), exact_blend: ($p.9 == '1'), phases: 96, cpu_checksum: $p.11, gpu_checksum: $p.12}
}

export def validate-parity [parity: record, run: record] {
    if $parity.adapter != ($run.meta | skip 7) { fail 'parity and timed adapters differ' }
}

# Nearest-rank quantiles on the retained individual completed-frame samples.
export def summary [samples: list] {
    if ($samples | is-empty) { fail 'empty samples' }
    let values = ($samples | get ns | sort)
    let n = ($values | length)
    let rank = {|p| (($n * $p / 100 | math ceil | into int) - 1) }
    {count: $n, median_ns: ($values | get (do $rank 50)), p95_ns: ($values | get (do $rank 95)), p99_ns: ($values | get (do $rank 99)), max_ns: ($values | last)}
}

export def validate-pair [a: record, b: record] {
    if $a.meta != $b.meta { fail 'fixture, frame count or adapter identity changed' }
    if $a.checks != $b.checks { fail 'warmup/final image checksums differ' }
}

def cmd [name: string, args: list<string>] {
    let r = (do { ^$name ...$args } | complete)
    if $r.exit_code != 0 { fail $"command failed: ($name) ($args | str join ' '): ($r.stderr)" }
    $r.stdout | str trim
}

def free-kib [path: string] {
    let df = (cmd 'df' ['-Pk' $path] | lines | last | str trim | split row -r '\s+' | where {|s| not ($s | is-empty) })
    if ($df | length) < 6 { fail 'cannot parse df' }
    natural $df.3 'available KiB'
}

def fingerprints [source: string, executable: string] {
    if not ($executable | path exists) { fail $"executable missing: ($executable)" }
    let root = (cmd 'git' ['-C' $source 'rev-parse' '--show-toplevel'] | path expand)
    if $root != ($source | path expand) { fail 'source path must be the worktree root' }
    let status = (cmd 'git' ['-C' $source 'status' '--porcelain=v1' '--untracked-files=all'])
    if not ($status | is-empty) { fail $"source tree not clean: ($source)" }
    let head = (cmd 'git' ['-C' $source 'rev-parse' '--verify' 'HEAD^{commit}'])
    let lock = ($source | path join 'Cargo.lock')
    let fixture = ($source | path join 'crates/sumie/tests/gpu_tail.rs')
    if not ($lock | path exists) or not ($fixture | path exists) { fail 'source lock or fixture missing' }
    {head: $head, lock_sha256: (open --raw $lock | hash sha256), fixture_sha256: (open --raw $fixture | hash sha256), executable_sha256: (open --raw $executable | hash sha256)}
}

# A manifest is an operator attestation, not cryptographic proof of a build.
export def validate-manifest [manifest: record, fingerprint: record, rustc: string] {
    if (($manifest | columns | sort) != [command executable_sha256 fixture_sha256 lock_sha256 rustc_vv schema source_clean source_commit]) { fail 'build manifest fields' }
    if $manifest.schema != 1 or $manifest.source_clean != true or $manifest.command != 'cargo test --locked --offline --release -p sumie --features gpu-profile --test gpu_tail --no-run' { fail 'build manifest mode' }
    if $manifest.source_commit != $fingerprint.head or $manifest.lock_sha256 != $fingerprint.lock_sha256 or $manifest.fixture_sha256 != $fingerprint.fixture_sha256 or $manifest.executable_sha256 != $fingerprint.executable_sha256 or $manifest.rustc_vv != $rustc { fail 'build manifest does not match process provenance' }
}

# Load and power are operator observations, not independently measured by this script.
export def validate-preflight [p: record, now: datetime] {
    if (($p | columns | sort) != [external_guard_description external_guard_running load_samples no_competing_builds on_ac_power schema]) or $p.schema != 1 or $p.on_ac_power != true or $p.no_competing_builds != true or $p.external_guard_running != true or (($p.external_guard_description | describe) != 'string') or ($p.external_guard_description | str trim | is-empty) { fail 'preflight attestation fields' }
    if ($p.load_samples | length) != 3 { fail 'three load checks required' }
    mut times = []
    for sample in $p.load_samples {
        if (($sample | columns | sort) != [at load_1m]) or (($sample.load_1m | describe) not-in [int float]) or not ($sample.load_1m >= 0 and $sample.load_1m <= 2) { fail 'invalid load check' }
        let t = (try { $sample.at | into datetime } catch { fail 'invalid load check time' })
        $times = ($times | append $t)
    }
    if (($times.1 - $times.0) < 30sec) or (($times.2 - $times.1) < 30sec) or ($times.2 > $now) or (($now - $times.2) > 2min) { fail 'load checks not spaced or fresh' }
}

def check-disk [paths: list<string>, minimum: int] {
    for p in $paths { if (free-kib $p) < $minimum { fail $"disk guard for ($p): less than ($minimum) KiB" } }
}

def parity-process [exe: string] {
    let result = (with-env {SUMIE_GPU_REQUIRED: '1'} { do { ^$exe '--ignored' '--exact' 'q9_cpu_gpu_fixture_pixel_parity_required_adapter' '--nocapture' '--test-threads=1' } | complete })
    if $result.exit_code != 0 or $result.stdout !~ 'test result: ok\. 1 passed;' or (($result.stdout + $result.stderr) | str contains 'SKIPPED:') { fail 'required CPU/GPU parity failed or did not run' }
    $result | merge {parsed: (parse-parity $result.stdout)}
}

# `--conditions-attested` includes a separately supervised, continuous 16-GiB
# guard; this runner checks only at process boundaries. See docs/Q9-GPU-TAIL.md.
def main [source_a: path, executable_a: path, manifest_a: path, source_b: path, executable_b: path, manifest_b: path, preflight: path, output: path, --pairs: int = 20, --frames: int = 300, --conditions-attested] {
    if not $conditions_attested { fail 'explicit quiet-machine and external disk-guard attestation required' }
    if $pairs < 2 or $pairs > 100 or (($pairs mod 2) != 0) or $frames < 100 or $frames > 5000 { fail 'pairs or frames outside bounds' }
    if ($output | path exists) { fail 'refusing to overwrite output' }
    let a = ($source_a | path expand); let b = ($source_b | path expand)
    let ea = ($executable_a | path expand); let eb = ($executable_b | path expand)
    let out = ($output | path expand)
    let out_dir = ($out | path dirname)
    if not ($out_dir | path exists) { fail 'output directory must already exist' }
    if ($out | str starts-with $"($a)/") or ($out | str starts-with $"($b)/") { fail 'output must be outside source trees' }
    let ma = ($manifest_a | path expand); let mb = ($manifest_b | path expand); let pf = ($preflight | path expand)
    let runner_hash = (open --raw $SCRIPT | hash sha256)
    let preflight_hash = (open --raw $pf | hash sha256)
    let conditions = (open $pf)
    validate-preflight $conditions (date now)
    let disk_paths = [$out_dir $a $b $ea $eb '/tmp']
    check-disk $disk_paths 20971520
    let before_a = (fingerprints $a $ea); let before_b = (fingerprints $b $eb)
    if $before_a.lock_sha256 != $before_b.lock_sha256 or $before_a.fixture_sha256 != $before_b.fixture_sha256 { fail 'lockfile or fixture differs between arms' }
    let toolchain = (cmd 'rustc' ['-Vv'])
    if not ($toolchain | str starts-with 'rustc 1.90.') { fail 'Rust 1.90 toolchain required' }
    let nu_version = (cmd 'nu' ['--version']); let git_version = (cmd 'git' ['--version'])
    let manifest_before_a = (open --raw $ma | hash sha256); let manifest_before_b = (open --raw $mb | hash sha256)
    let build_a = (open $ma); let build_b = (open $mb)
    validate-manifest $build_a $before_a $toolchain
    validate-manifest $build_b $before_b $toolchain
    let cpus = (sys cpu)
    let machine = {system: (sys host | reject hostname uptime boot_time), cpu: ($cpus | first | select -o brand vendor_id), logical_cpus: ($cpus | length), memory_total_bytes: (sys mem | get total | into int)}
    let environment = ($env | transpose name value | where {|row| ($row.name | str starts-with 'WGPU_') or ($row.name in ['RUSTFLAGS' 'CARGO_ENCODED_RUSTFLAGS' 'VK_ICD_FILENAMES' 'VK_DRIVER_FILES']) } | sort-by name)
    validate-preflight $conditions (date now)
    check-disk $disk_paths 16777216
    let parity_a = (parity-process $ea)
    check-disk $disk_paths 16777216
    let parity_b = (parity-process $eb)
    if $parity_a.parsed != $parity_b.parsed { fail 'CPU/GPU parity checksums, threshold mode or adapters differ between arms' }
    validate-preflight $conditions (date now)
    mut runs = []
    let started = (date now | format date '%+')
    for pair in 0..<($pairs) {
        let order = (if ($pair mod 2) == 0 { ['a' 'b'] } else { ['b' 'a'] })
        for arm in $order {
            check-disk $disk_paths 16777216
            let exe = (if $arm == 'a' { $ea } else { $eb })
            let result = (with-env {Q9_FRAMES: ($frames | into string), SUMIE_GPU_REQUIRED: '1'} { do { ^$exe '--ignored' '--exact' 'gpu_tail_fixture' '--nocapture' '--test-threads=1' } | complete })
            if $result.exit_code != 0 { fail $"process failed for pair ($pair) arm ($arm): ($result.stderr)" }
            let parsed = (parse-run $result.stdout $frames)
            validate-parity (if $arm == 'a' { $parity_a.parsed } else { $parity_b.parsed }) $parsed
            if not ($runs | is-empty) { validate-pair $runs.0.parsed $parsed }
            $runs = ($runs | append {pair: $pair, arm: $arm, exit_code: $result.exit_code, parsed: $parsed, stdout: $result.stdout, stderr: $result.stderr})
        }
    }
    if (fingerprints $a $ea) != $before_a or (fingerprints $b $eb) != $before_b { fail 'source, lockfile, fixture or executable changed during run' }
    if (cmd 'rustc' ['-Vv']) != $toolchain { fail 'toolchain changed during run' }
    if (open --raw $ma | hash sha256) != $manifest_before_a or (open --raw $mb | hash sha256) != $manifest_before_b { fail 'build manifest changed during run' }
    if (open --raw $pf | hash sha256) != $preflight_hash or (open --raw $SCRIPT | hash sha256) != $runner_hash { fail 'preflight or runner changed during run' }
    check-disk $disk_paths 16777216
    let sa = ($runs | where arm == 'a' | get parsed.samples | flatten)
    let sb = ($runs | where arm == 'b' | get parsed.samples | flatten)
    {schema: 2, kind: 'offscreen_gpu_completed_frame', metric: 'cpu_wall_ns_through_device_poll_not_gpu_timestamp_or_present', runner_sha256: $runner_hash, started: $started, finished: (date now | format date '%+'), conditions_attested: true, preflight_attestation: $conditions, preflight_sha256: $preflight_hash, source_a: $a, source_b: $b, executable_a: $ea, executable_b: $eb, provenance_a: $before_a, provenance_b: $before_b, build_attestation_a: $build_a, build_attestation_b: $build_b, build_manifest_sha256_a: $manifest_before_a, build_manifest_sha256_b: $manifest_before_b, parity_a: $parity_a, parity_b: $parity_b, rustc: $toolchain, nushell: $nu_version, git: $git_version, host: $machine, environment: $environment, pairs: $pairs, frames_per_process: $frames, summaries: {a: (summary $sa), b: (summary $sb)}, runs: $runs} | to json --indent 2 | save $out
}

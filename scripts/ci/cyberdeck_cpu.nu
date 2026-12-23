# Paired CPU baseline on a disposable hosted VM, not release or physical GPU evidence.
# The exported validator is also usable against synthetic receipts without Cargo.
export def validate_receipt [log: string, revision: string, pattern: string, rounds: int] {
    if $revision !~ '^[0-9a-f]{40}$' or $pattern not-in ['on' 'off'] or $rounds < 20 {
        error make {msg: 'invalid expected receipt inputs'}
    }
    let lines = ($log | lines | ansi strip)
    let test = 'cyberdeck_list_cpu_matched_frames'
    let test_count = ($lines | where {|l| $l | str contains $'test ($test) ...' } | length)
    let verdict_count = ($lines | where {|l| $l =~ 'test result: ok\. 1 passed; 0 failed;' } | length)
    if $test_count != 1 or $verdict_count != 1 {
        error make {msg: 'missing exact test or successful single-test verdict'}
    }
    let prov = ($lines | where {|l| $l | str contains 'list_cpu,revision=' })
    if ($prov | length) != 1 { error make {msg: 'missing or repeated list provenance'} }
    let p = $prov.0
    for token in [$'revision=($revision),' 'mode=paired,' $'pattern=($pattern),' $'rounds=($rounds),' 'resolution=1024x600,' 'warm=6,' 'boundary=frame_plus_pixel,' 'invalidate=outside'] {
        if not ($p | str contains $token) { error make {msg: $'invalid provenance: ($token)'} }
    }
    let gates = ($lines | where {|l| $l | str starts-with 'pixel_gate,' })
    if ($gates | length) != 4 { error make {msg: 'expected four pixel gates'} }
    for theme in [dark light] {
        for phase in [before after] {
            let prefix = $'pixel_gate,pattern=($pattern),theme=($theme),phase=($phase),mean='
            let gate = ($gates | where {|l| $l | str starts-with $prefix })
            if ($gate | length) != 1 { error make {msg: $'missing pixel gate ($pattern) ($theme) ($phase)'} }
            let parsed = ($gate.0 | parse --regex '^pixel_gate,pattern=(?<pattern>on|off),theme=(?<theme>dark|light),phase=(?<phase>before|after),mean=(?<mean>[0-9]+\.[0-9]+),max_flat=(?<flat>[0-9]+)$')
            if ($parsed | length) != 1 or (($parsed.0.mean | into float) >= 1.0) or (($parsed.0.flat | into int) > 8) {
                error make {msg: 'invalid or failing pixel gate'}
            }
        }
    }
    # libtest writes its test-name prefix to stdout immediately before the
    # first sample when --nocapture is active.
    let normalized = ($lines | each {|l| $l | str replace $'test ($test) ... ' '' })
    let sample_lines = ($normalized | where {|l| $l | str starts-with 'sample,' })
    if ($sample_lines | length) != (8 * $rounds) { error make {msg: 'wrong number of raw samples'} }
    let raw = ($sample_lines | parse --regex '^sample,(?<pattern>on|off),(?<theme>dark|light),(?<round>[0-9]+),(?<slot>[0-3]),(?<engine>sumie|vello),(?<ns>[0-9]+)$')
    if ($raw | length) != ($sample_lines | length) { error make {msg: 'malformed sample'} }
    mut summaries = []
    for theme in [dark light] {
        let current = ($raw | where theme == $theme)
        if ($current | length) != (4 * $rounds) { error make {msg: $'wrong sample count for ($theme)'} }
        for item in ($current | enumerate) {
            let round = ($item.index // 4)
            let slot = ($item.index mod 4)
            let order = (if ($round mod 2) == 0 { [sumie vello vello sumie] } else { [vello sumie sumie vello] })
            let r = $item.item
            if $r.pattern != $pattern or ($r.round | into int) != $round or ($r.slot | into int) != $slot or $r.engine != ($order | get $slot) or ($r.ns | into int) <= 0 {
                error make {msg: $'invalid ABBA/BAAB slot ($theme) ($round) ($slot)'}
            }
        }
        for engine in [sumie vello] {
            let sorted = ($current | where engine == $engine | get ns | each {|ns| $ns | into int } | sort)
            let n = ($sorted | length)
            if $n != (2 * $rounds) { error make {msg: 'incorrect engine sample count'} }
            $summaries = ($summaries | append {pattern: $pattern, theme: $theme, engine: $engine, mode: paired, boundary: frame_plus_pixel, samples: $n, p50_ns: ($sorted | get ((($n * 50 + 99) // 100) - 1)), p95_ns: ($sorted | get ((($n * 95 + 99) // 100) - 1)), p99_ns: ($sorted | get ((($n * 99 + 99) // 100) - 1))})
        }
    }
    $summaries
}

# Lightweight controls: `nu -c 'use scripts/ci/cyberdeck_cpu.nu receipt_controls; receipt_controls'`.
export def receipt_controls [] {
    let rev = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'
    mut lines = [$'list_cpu,revision=($rev),host="host",mode=paired,pattern=on,rounds=20,resolution=1024x600,warm=6,boundary=frame_plus_pixel,invalidate=outside' 'test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out']
    for theme in [dark light] {
        for phase in [before after] { $lines = ($lines | append $'pixel_gate,pattern=on,theme=($theme),phase=($phase),mean=0.123456,max_flat=1') }
        for round in 0..<20 {
            let order = if ($round mod 2) == 0 { [sumie vello vello sumie] } else { [vello sumie sumie vello] }
            for slot in 0..3 { $lines = ($lines | append $'sample,on,($theme),($round),($slot),($order | get $slot),1000') }
        }
    }
    let valid = (($lines | str join "\n") | str replace 'sample,on,dark,0,0,sumie,1000' 'test cyberdeck_list_cpu_matched_frames ... sample,on,dark,0,0,sumie,1000')
    let summary = (validate_receipt $valid $rev on 20)
    if (($summary | length) != 4) or ($summary | any {|r| $r.samples != 40 or $r.p99_ns != 1000 }) { error make {msg: 'summary control failed'} }
    let invalid = [
        ($valid | str replace 'sample,on,dark,0,0,sumie,1000' 'sample,on,dark,0,0,vello,1000')
        ($valid | str replace 'pixel_gate,pattern=on,theme=dark,phase=before,mean=0.123456,max_flat=1' 'pixel_gate,pattern=on,theme=dark,phase=before,mean=1.000000,max_flat=1')
        ($valid | str replace 'test result: ok. 1 passed; 0 failed;' 'test result: ok. 0 passed; 0 failed;')
        ($valid | str replace 'sample,on,dark,0,0,sumie,1000' 'sample,off,dark,0,0,sumie,1000')
        ($valid | str replace 'sample,on,dark,0,0,sumie,1000' '')
    ]
    for text in $invalid {
        let rejected = (try { validate_receipt $text $rev on 20 | ignore; false } catch { true })
        if not $rejected { error make {msg: 'invalid receipt accepted'} }
    }
    print 'Cyberdeck receipt controls passed: valid plus five invalid receipts'
}

def main [output: path] {
    receipt_controls
    mkdir $output
    let revision = (^git rev-parse HEAD | str trim)
    let expected = ($env.GITHUB_SHA? | default $revision)
    let status = (^git status --porcelain --untracked-files=no | str trim)
    if $revision != $expected or not ($status | is-empty) { error make {msg: 'checkout must match expected SHA and tracked files must be clean'} }
    let host = (^uname -smr | str trim)
    let compiler = (^rustc -Vv | str trim)
    ^lscpu | save ($output | path join 'cpu.txt')
    {
        revision: $revision
        host: $host
        compiler: $compiler
        runner_image: ($env.ImageVersion? | default 'unknown')
        run: ($env.GITHUB_RUN_ID? | default 'local')
        scope: 'hosted CPU, non-exclusive, no cross-host or release claim'
        rounds: 500
        patterns: [on off]
    } | to json | save ($output | path join 'provenance.json')
    mut results = []
    mut failed = false
    for pattern in [on off] {
        let run = (with-env {
            FUSUMA_LIST_REV: $revision
            FUSUMA_LIST_HOST: $'hosted non-exclusive ($host); ($compiler | lines | first)'
            FUSUMA_LIST_MODE: paired
            FUSUMA_LIST_PATTERN: $pattern
            FUSUMA_LIST_SAMPLES: '500'
            CARGO_BUILD_JOBS: '2'
        } {
            do { ^cargo test --release --locked -p vello-oracle --test cyberdeck_list_profile -- --exact cyberdeck_list_cpu_matched_frames --ignored --nocapture --test-threads 1 } | complete
        })
        # Separate stdout/stderr are retained; correctness gates are on stderr.
        $run.stdout | save ($output | path join $'($pattern)-stdout.log')
        $run.stderr | save ($output | path join $'($pattern)-stderr.log')
        {exit_code: $run.exit_code} | to json | save ($output | path join $'($pattern)-status.json')
        let validated = (try { validate_receipt ($run.stdout + "\n" + $run.stderr) $revision $pattern 500 } catch {|err|
            print --stderr $'Receipt ($pattern) failed: ($err.msg)'
            null
        })
        if $run.exit_code != 0 or $validated == null {
            $failed = true
        } else {
            $results = ($results | append $validated)
        }
    }
    $results | to json --indent 2 | save ($output | path join 'summary.json')
    if $failed { error make {msg: 'Cyberdeck baseline failed; inspect retained logs'} }
}

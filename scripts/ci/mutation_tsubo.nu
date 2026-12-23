#!/usr/bin/env nu
# Deterministic, bounded engine mutation shards. Importing helpers does not run Cargo.
const ROOT = (path self | path dirname | path join '..' '..' | path expand --strict)

export def profiles [] {
    [
        {name: tsubo, package: tsubo, features: '', paths: ['crates/tsubo/src/**/*.rs'], exclude: ['crates/tsubo/src/kani_definite_fill.rs']}
        {name: sumie-core, package: sumie, features: '', paths: ['crates/sumie/src/**/*.rs'], exclude: ['crates/sumie/src/gpu/**/*.rs' 'crates/sumie/src/cpu/text.rs' 'crates/sumie/src/cpu/text/**/*.rs' 'crates/sumie/src/cpu/icon.rs']}
        {name: sumie-text-icons, package: sumie, features: 'text,icons,bitmap-color', paths: ['crates/sumie/src/**/*.rs'], exclude: ['crates/sumie/src/gpu/**/*.rs']}
        {name: sumie-gpu-unit, package: sumie, features: 'gpu-profile,icons,bitmap-color', paths: ['crates/sumie/src/**/*.rs'], exclude: []}
    ]
}

export def profile [name: string] {
    let found = (profiles | where name == $name)
    if ($found | length) != 1 { error make {msg: 'INPUT ERROR: unknown profile'} }
    $found.0
}

export def validate-inputs [mode: string, expected: string, head: string, base: string, status: string, shard: int, shards: int] {
    if $mode not-in ['schedule' 'changed'] { error make {msg: 'INPUT ERROR: mode must be schedule or changed'} }
    if $expected !~ '^[a-f0-9]{40}$' or $expected != $head { error make {msg: 'INPUT ERROR: expected full SHA must equal HEAD'} }
    if not ($status | str trim | is-empty) { error make {msg: 'INPUT ERROR: checkout must be clean'} }
    if $mode == 'changed' and ($base !~ '^[a-f0-9]{40}$' or $base == $head) { error make {msg: 'INPUT ERROR: changed mode requires a distinct full base SHA'} }
    if $mode == 'schedule' and not ($base | is-empty) { error make {msg: 'INPUT ERROR: schedule mode takes no base SHA'} }
    let expected_shards = (if $mode == 'schedule' { 64 } else { 8 })
    if $shards != $expected_shards or $shard < 1 or $shard > $shards { error make {msg: 'INPUT ERROR: invalid shard for mode'} }
}

export def selected-count [selection: list] {
    let n = ($selection | length)
    if $n > 250 { error make {msg: 'TOO MANY MUTANTS: shard exceeds 250; split the scope before running'} }
    $n
}

export def verify-outcomes [outcomes: record, selected: int] {
    let summary = ($outcomes | select total_mutants caught missed timeout unviable)
    if $summary.total_mutants != $selected or $summary.caught != $selected or $summary.missed != 0 or $summary.timeout != 0 or $summary.unviable != 0 {
        error make {msg: $'INCOMPLETE OR NON-GREEN MUTATION RESULT: ($summary | to json -r)'}
    }
}

export def approved-exclusions [ledger: record, name: string, mutants: list, blob_for: closure] {
    if $ledger.schema != 1 { error make {msg: 'INPUT ERROR: unsupported exclusion schema'} }
    let allowed_profiles = (profiles | get name)
    if ($ledger.entries | any {|entry| $entry.profile not-in $allowed_profiles }) { error make {msg: 'INPUT ERROR: unknown exclusion profile'} }
    let entries = ($ledger.entries | where profile == $name)
    if (($entries | get -o name | default [] | uniq | length) != ($entries | length)) { error make {msg: 'INPUT ERROR: duplicate mutant exclusion'} }
    mut filters = []
    for entry in $entries {
        if ($entry.reason | str length) < 30 or ($entry.review | str length) < 8 { error make {msg: 'INPUT ERROR: exclusion needs specific rationale and review reference'} }
        if $entry.source_blob !~ '^[a-f0-9]{40}$' or $entry.diff_sha256 !~ '^[a-f0-9]{64}$' { error make {msg: 'INPUT ERROR: invalid exclusion hashes'} }
        let matched = ($mutants | where name == $entry.name)
        if ($matched | length) != 1 { error make {msg: 'INPUT ERROR: exclusion no longer identifies exactly one mutant'} }
        let mutant = $matched.0
        if (do $blob_for $mutant.file) != $entry.source_blob or ($mutant.diff | hash sha256) != $entry.diff_sha256 {
            error make {msg: 'INPUT ERROR: stale exclusion source or mutation diff'}
        }
        let escaped = ($entry.name | str replace --all --regex '([.\\+*?()\[\]{}^$|])' '\$1')
        $filters = ($filters | append [--exclude-re $'^(($escaped))$'])
    }
    $filters
}

export def selection-args [mode: string, diff: string, p: record, shard: int, shards: int] {
    mut args = []
    for path in $p.paths { $args = ($args | append [-f $path]) }
    for path in $p.exclude { $args = ($args | append [-e $path]) }
    if not ($p.features | is-empty) { $args = ($args | append [--features $p.features]) }
    if $mode == 'changed' { $args = ($args | append [--in-diff $diff]) }
    $args | append [--shard $'($shard)/($shards)']
}

def main [mode: string, expected: string, base: string, name: string, lane: int, week_group: int, output: path] {
    let head = (^git -C $ROOT rev-parse HEAD | str trim)
    let status = (^git -C $ROOT status --porcelain --untracked-files=normal | str trim)
    if $lane < 1 or $lane > 8 or $week_group < 0 or $week_group > 7 { error make {msg: 'INPUT ERROR: lane must be 1..8 and week group 0..7'} }
    let shards = (if $mode == 'schedule' { 64 } else { 8 })
    let shard = (if $mode == 'schedule' { $week_group * 8 + $lane } else { $lane })
    validate-inputs $mode $expected $head $base $status $shard $shards
    let p = (profile $name)
    let out = ($output | path expand)
    if ($out | path exists) { error make {msg: 'INPUT ERROR: output directory already exists'} }
    mkdir $out
    let diff = ($out | path join 'changes.diff')
    if $mode == 'changed' {
        let check = (do { ^git -C $ROOT merge-base --is-ancestor $base $head } | complete)
        if $check.exit_code != 0 { error make {msg: 'INPUT ERROR: base must exist and be an ancestor of HEAD'} }
        let changes = (do { ^git -C $ROOT diff --no-ext-diff --unified=0 $base $head -- crates/tsubo/src crates/sumie/src } | complete)
        if $changes.exit_code != 0 { error make {msg: 'INPUT ERROR: could not construct source diff'} }
        $changes.stdout | save $diff
    }
    let ledger = (open ($ROOT | path join 'docs' 'plans' 'ENGINE-MUTANT-EXCLUSIONS.json'))
    let applicable = ($ledger.entries | where profile == $name)
    let catalog = (if ($applicable | is-empty) { [] } else {
        mut files = []
        for path in $p.paths { $files = ($files | append [-f $path]) }
        for path in $p.exclude { $files = ($files | append [-e $path]) }
        let feature_args = (if ($p.features | is-empty) { [] } else { [--features $p.features] })
        let file_args = $files
        let listed = (do { cd $ROOT; ^cargo mutants --no-config -p $p.package --no-default-features ...$feature_args ...$file_args --list --json } | complete)
        if $listed.exit_code != 0 { error make {msg: 'SELECTION FAILURE: cannot validate exclusions'} }
        $listed.stdout | from json
    })
    let filters = (approved-exclusions $ledger $name $catalog {|file| ^git -C $ROOT hash-object $file | str trim })
    $applicable | to json --indent 2 | save ($out | path join 'exclusions.json')
    let args = ((selection-args $mode $diff $p $shard $shards) | append $filters)
    {mode: $mode, head: $head, base: $base, profile: $p, shard: $shard, shards: $shards, rustc: (^rustc -Vv), cargo: (^cargo -V), mutants: (^cargo mutants --version), scope: 'Rust unit tests; GPU feature compilation is not physical GPU evidence'} | to json --indent 2 | save ($out | path join 'provenance.json')
    let listing = (do { cd $ROOT; ^cargo mutants --no-config -p $p.package --no-default-features ...$args --list --json } | complete)
    $listing.stdout | save ($out | path join 'selection.json')
    $listing.stderr | ansi strip | save ($out | path join 'selection.stderr')
    if $listing.exit_code != 0 { error make {msg: 'SELECTION FAILURE: cargo-mutants could not list mutants'} }
    let n = (selected-count ($listing.stdout | from json))
    if $n == 0 {
        {status: 'NO_MUTANTS_SELECTED', selected: 0, note: 'This shard contributes no mutation evidence; inspect the full matrix.'} | to json --indent 2 | save ($out | path join 'status.json')
        print 'NO MUTANTS SELECTED: no mutation evidence for this shard.'
        return
    }
    let feature_args = (if ($p.features | is-empty) { [] } else { [--features $p.features] })
    let baseline = (do { cd $ROOT; ^cargo test --locked --offline -p $p.package --no-default-features ...$feature_args --lib } | complete)
    $baseline.stdout | ansi strip | save ($out | path join 'baseline.stdout')
    $baseline.stderr | ansi strip | save ($out | path join 'baseline.stderr')
    {exit_code: $baseline.exit_code} | to json | save ($out | path join 'baseline-status.json')
    if $baseline.exit_code != 0 { error make {msg: 'BASELINE FAILURE: unmutated unit tests failed'} }
    let run = (do { cd $ROOT; ^cargo mutants --no-config -p $p.package --no-default-features ...$args --baseline run --jobs 1 --timeout 120 --build-timeout 300 --cargo-arg=--locked --output $out -- --lib } | complete)
    $run.stdout | ansi strip | save ($out | path join 'driver.stdout')
    $run.stderr | ansi strip | save ($out | path join 'driver.stderr')
    {exit_code: $run.exit_code, selected: $n} | to json | save ($out | path join 'driver-status.json')
    print $run.stdout
    print --stderr $run.stderr
    if $run.exit_code != 0 { error make {msg: 'MUTATION RUN NOT GREEN: inspect survivors, timeouts, unviable and errors separately'} }
    let result_file = ($out | path join 'mutants.out' 'outcomes.json')
    if not ($result_file | path exists) { error make {msg: 'INCOMPLETE: outcomes.json missing'} }
    verify-outcomes (open $result_file) $n
    {status: 'ALL_SELECTED_CAUGHT', selected: $n} | to json --indent 2 | save ($out | path join 'status.json')
    print 'Selected mutants caught; inspect all shards before assessing scope.'
}

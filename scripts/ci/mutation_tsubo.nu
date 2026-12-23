#!/usr/bin/env nu
# A bounded cargo-mutants pilot; importable helpers never launch mutations.
const ROOT = (path self | path dirname | path join '..' '..' | path expand --strict)

export def validate-inputs [mode: string, expected: string, head: string, base: string, status: string] {
    if $mode not-in ['schedule' 'changed'] { error make {msg: 'INPUT ERROR: mode must be schedule or changed'} }
    if $expected !~ '^[a-f0-9]{40}$' or $expected != $head { error make {msg: 'INPUT ERROR: expected full SHA must equal HEAD'} }
    if not ($status | str trim | is-empty) { error make {msg: 'INPUT ERROR: checkout must be clean'} }
    if $mode == 'changed' and ($base !~ '^[a-f0-9]{40}$' or $base == $head) {
        error make {msg: 'INPUT ERROR: changed mode requires a distinct full base SHA'}
    }
    if $mode == 'schedule' and not ($base | is-empty) { error make {msg: 'INPUT ERROR: schedule mode takes no base SHA'} }
}

# A zero-selection run cannot provide mutation evidence. Keep manual jobs bounded.
export def selected-count [selection: list] {
    let n = ($selection | length)
    if $n == 0 { error make {msg: 'NO MUTANTS SELECTED: no mutation result; inspect the diff or pilot scope'} }
    if $n > 50 { error make {msg: 'TOO MANY MUTANTS: limit is 50; select a smaller diff'} }
    $n
}

# A partial run, survivor, timeout or unviable mutant is not a clean result.
export def verify-outcomes [outcomes: record, selected: int] {
    let summary = ($outcomes | select total_mutants caught missed timeout unviable)
    if $summary.total_mutants != $selected or $summary.caught != $selected or $summary.missed != 0 or $summary.timeout != 0 or $summary.unviable != 0 {
        error make {msg: $'INCOMPLETE OR NON-GREEN MUTATION RESULT: ($summary | to json -r)'}
    }
}

export def selection-args [mode: string, diff: string] {
    if $mode == 'schedule' {
        # Fixed, reproducible shard of one small pure source file; not full coverage.
        [-f crates/tsubo/src/anchor.rs --shard 1/20]
    } else {
        [-f 'crates/tsubo/src/*.rs' --in-diff $diff]
    }
}

def main [mode: string, expected: string, base: string, output: path] {
    let head = (^git -C $ROOT rev-parse HEAD | str trim)
    let status = (^git -C $ROOT status --porcelain --untracked-files=normal | str trim)
    validate-inputs $mode $expected $head $base $status
    let out = ($output | path expand)
    if ($out | path exists) { error make {msg: 'INPUT ERROR: output directory already exists'} }
    mkdir $out
    let diff = ($out | path join 'changes.diff')
    if $mode == 'changed' {
        let check = (do { ^git -C $ROOT merge-base --is-ancestor $base $head } | complete)
        if $check.exit_code != 0 { error make {msg: 'INPUT ERROR: base must exist and be an ancestor of HEAD'} }
        let changes = (do { ^git -C $ROOT diff --no-ext-diff --unified=0 $base $head -- crates/tsubo/src } | complete)
        if $changes.exit_code != 0 { error make {msg: 'INPUT ERROR: could not construct source diff'} }
        $changes.stdout | save $diff
    }
    let args = (selection-args $mode $diff)
    {mode: $mode, head: $head, base: $base, rustc: (^rustc -Vv), cargo: (^cargo -V), mutants: (^cargo mutants --version), scope: 'tsubo unit tests only; bounded selection, not whole-project coverage'} | to json --indent 2 | save ($out | path join 'provenance.json')
    let listing = (do { cd $ROOT; ^cargo mutants --no-config -p tsubo ...$args --list --json } | complete)
    $listing.stdout | save ($out | path join 'selection.json')
    $listing.stderr | ansi strip | save ($out | path join 'selection.stderr')
    if $listing.exit_code != 0 { error make {msg: 'SELECTION FAILURE: cargo-mutants could not list mutants'} }
    let n = (selected-count ($listing.stdout | from json))
    print $'Selected ($n) mutants; running the unmutated unit-test baseline.'
    let baseline = (do { cd $ROOT; ^cargo test --locked --offline -p tsubo --lib } | complete)
    $baseline.stdout | ansi strip | save ($out | path join 'baseline.stdout')
    $baseline.stderr | ansi strip | save ($out | path join 'baseline.stderr')
    {exit_code: $baseline.exit_code} | to json | save ($out | path join 'baseline-status.json')
    if $baseline.exit_code != 0 { error make {msg: 'BASELINE FAILURE: unmutated Tsubo unit tests failed'} }
    # Cargo-mutants owns its own temporary copy. Baseline is mandatory; neither
    # timeouts, unviable mutants, survivors nor infrastructure failures are counted as caught.
    let run = (do { cd $ROOT; ^cargo mutants --no-config -p tsubo ...$args --baseline run --jobs 1 --timeout 120 --build-timeout 300 --cargo-arg=--locked --output $out -- --lib } | complete)
    $run.stdout | ansi strip | save ($out | path join 'driver.stdout')
    $run.stderr | ansi strip | save ($out | path join 'driver.stderr')
    {exit_code: $run.exit_code, selected: $n} | to json | save ($out | path join 'driver-status.json')
    print $run.stdout
    print --stderr $run.stderr
    if $run.exit_code != 0 { error make {msg: 'MUTATION RUN NOT GREEN: inspect baseline, survivors, timeouts, unviable and errors separately in mutants.out'} }
    let result_file = ($out | path join 'mutants.out' 'outcomes.json')
    if not ($result_file | path exists) { error make {msg: 'INCOMPLETE: outcomes.json missing'} }
    verify-outcomes (open $result_file) $n
    print 'All selected mutants were caught; this is not full mutation coverage.'
}

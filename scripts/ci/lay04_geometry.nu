#!/usr/bin/env nu
# Non-timed LAY-04 retained geometry, from a fresh target and the exact binary.
const ROOT = (path self | path dirname | path join '..' '..' | path expand --strict)

export def guard [expected: string, head: string, status: string] {
    if $expected !~ '^[0-9a-f]{40}$' or $expected != $head {
        error make {msg: 'expected full checkout SHA must equal HEAD'}
    }
    if ($status | str trim | is-not-empty) { error make {msg: 'checkout must be clean'} }
}

# Parse Cargo's JSON, not a possibly stale same-version executable in another target.
export def selected-binary [stdout: string, source: string, target: string] {
    let matches = ($stdout | lines | where {|line| ($line | str trim | is-not-empty)} | each {|line| $line | from json } | where {|item|
        (($item.reason? | default '') == 'compiler-artifact' and ($item.target.name? | default '') == 'walks_agree' and ('test' in ($item.target.kind? | default [])) and ($item.profile.test? | default false) and ($item.target.src_path? | default '') == $source and ($item.executable? | default null) != null)
    })
    if ($matches | length) != 1 { error make {msg: 'expected one walks_agree test executable from Cargo'} }
    let exe = ($matches.0.executable | path expand --no-symlink)
    let target = ($target | path expand --no-symlink)
    if not ($exe | str starts-with ($target + '/')) { error make {msg: 'test executable is outside fresh target'} }
    $exe
}

export def required-receipts [] {
    let cases = [
        {name: fractional-column-wrap, nodes: 3}
        {name: row-wrap-flex-grow, nodes: 5}
        {name: row-wrap-flex-shrink, nodes: 4}
        {name: column-wrap-flex-grow, nodes: 5}
        {name: column-wrap-flex-shrink, nodes: 4}
        {name: grid-equal-four, nodes: 14}
    ]
    let matched = ($cases | each {|c| [0 1 2] | each {|edit| $'LAY04_MATCH case=($c.name) edit=($edit) nodes=($c.nodes)' } } | flatten)
    $matched ++ [
        'LAY04_REJECT case=fractional-column-half width=196'
        'LAY04_REJECT case=fractional-column-half width=212'
    ]
}

export def require-result [result: record] {
    if $result.exit_code != 0 { error make {msg: 'LAY-04 preflight failed'} }
    let lines = ($result.stdout | ansi strip | lines)
    if ((($lines | where {|line| $line == 'running 1 test'} | length) != 1) or (($lines | where {|line| $line == 'test lay04_matched_geometry_preflight ... ' } | length) != 1) or (($lines | where {|line| $line =~ '^test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured;' } | length) != 1)) {
        error make {msg: 'expected exactly one successful named test'}
    }
    let receipts = ($lines | where {|line| $line starts-with 'LAY04_' } | sort)
    if $receipts != (required-receipts | sort) { error make {msg: 'missing, duplicate or unexpected LAY-04 receipt'} }
}

def main [expected: string] {
    cd $ROOT
    let head = (^git rev-parse HEAD | str trim)
    guard $expected $head (^git status --porcelain --untracked-files=all)
    let dir = (mktemp -d --tmpdir 'fusuma-lay04.XXXXXXXX' | path expand --strict)
    let target = ($dir | path join 'target')
    let result = (try {
        $env.CARGO_BUILD_JOBS = '2'
        $env.CARGO_INCREMENTAL = '0'
        $env.CARGO_TARGET_DIR = $target
        $env.CARGO_TERM_COLOR = 'never'
        $env.RUSTC_WRAPPER = ''
        $env.RUSTC_WORKSPACE_WRAPPER = ''
        let built = (do { ^cargo test --locked --offline --release -p fusuma-ui --features 'box-model,alloc' --test walks_agree --no-run --message-format=json } | complete)
        print --stderr --no-newline $built.stderr
        if $built.exit_code != 0 { error make {msg: 'fresh LAY-04 build failed'} }
        let selected = (selected-binary $built.stdout ($ROOT | path join 'crates/fusuma-ui/tests/walks_agree.rs') $target)
        if not ($selected | path exists) { error make {msg: 'Cargo-selected executable missing'} }
        let exe = ($selected | path expand --strict)
        let canonical_target = ($target | path expand --strict)
        if not ($exe | str starts-with ($canonical_target + '/')) { error make {msg: 'resolved executable is outside fresh target'} }
        let exe_hash = (open --raw $exe | hash sha256)
        print $'source_sha=($head) lock_sha256=(open --raw Cargo.lock | hash sha256) binary_sha256=($exe_hash)'
        print (^rustc -Vv)
        print (^cargo -V)
        let ran = (do { run-external $exe ...[lay04_matched_geometry_preflight --exact --nocapture --test-threads=1] } | complete)
        print --no-newline $ran.stdout
        print --stderr --no-newline $ran.stderr
        if (open --raw $exe | hash sha256) != $exe_hash { error make {msg: 'test executable changed while running'} }
        guard $expected (^git rev-parse HEAD | str trim) (^git status --porcelain --untracked-files=all)
        require-result $ran
        {ok: true}
    } catch {|err| {ok: false, error: $err.msg} })
    # Only the directory created by this invocation is removed, also on failure.
    rm -rf $dir
    if not $result.ok { error make {msg: $result.error} }
    print 'LAY-04 exact retained geometry passed; no timings were measured.'
}

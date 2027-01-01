#!/usr/bin/env nu
# Non-timed, exact-source unit control for caller-owned indexed grid workspaces.
const ROOT = (path self | path dirname | path join '..' '..' | path expand --strict)
const TEST = 'tree::extended_tree_tests::indexed_batch_reorders_offsets_after_atomic_short_scratch'

export def require-result [result: record] {
    if $result.exit_code != 0 { error make {msg: 'indexed batch regression failed'} }
    let lines = ($result.stdout | ansi strip | lines)
    if (($lines | where {|line| $line == 'running 1 test'} | length) != 1 or
        ($lines | where {|line| $line == $'test ($TEST) ... ok'} | length) != 1 or
        ($lines | where {|line| $line =~ '^test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured;' } | length) != 1) {
        error make {msg: 'expected exactly one successful indexed batch regression'}
    }
}

export def guard [expected: string, head: string, status: string] {
    if $expected !~ '^[0-9a-f]{40}$' or $expected != $head or ($status | str trim | is-not-empty) {
        error make {msg: 'expected exact clean source revision'}
    }
}

def main [expected: string] {
    cd $ROOT
    let head = (^git rev-parse HEAD | str trim)
    guard $expected $head (^git status --porcelain --untracked-files=all)
    let dir = (mktemp -d -t 'fusuma-tsubo-indexed.XXXXXXXX' | path expand --strict)
    let result = (try {
        let exe = ($dir | path join 'tsubo-indexed')
        let build = (do { ^rustc --edition 2024 --test -D warnings --crate-name tsubo crates/tsubo/src/lib.rs -o $exe } | complete)
        print --stderr --no-newline $build.stderr
        if $build.exit_code != 0 or not ($exe | path exists) { error make {msg: 'fresh exact-source build failed'} }
        let hash = (open --raw $exe | hash sha256)
        print $'source_sha=($head) lock_sha256=(open --raw Cargo.lock | hash sha256) binary_sha256=($hash)'
        print (^rustc -Vv)
        let ran = (do { run-external $exe ...[$TEST --exact --test-threads=1] } | complete)
        print --no-newline $ran.stdout
        print --stderr --no-newline $ran.stderr
        require-result $ran
        if (open --raw $exe | hash sha256) != $hash { error make {msg: 'test executable changed while running'} }
        guard $expected (^git rev-parse HEAD | str trim) (^git status --porcelain --untracked-files=all)
        {ok: true}
    } catch {|err| {ok: false, error: $err.msg} })
    # Only the empty directory created by this invocation and its binary.
    rm -rf $dir
    if not $result.ok { error make {msg: $result.error} }
    print 'Indexed batch exact-source control passed; this is not a Kani proof.'
}

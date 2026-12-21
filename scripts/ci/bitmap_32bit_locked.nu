#!/usr/bin/env nu
# Only a pre-provisioned Linux runner may run the i686 bitmap gate. The lock
# serializes this gate across both CI hosts sharing the same scratch filesystem;
# other builds still require the owner's exclusive-slot scheduling.
# Usage: nu scripts/ci/bitmap_32bit_locked.nu /absolute/existing/scratch-root

export def outside_worktree [root: string, repo: string]: nothing -> bool {
    $root != $repo and not ($root | str starts-with $"($repo)/")
}

export def lock_command [root: string]: nothing -> list<string> {
    [flock -xn ($root | path join "bitmap-i686.lock") nu scripts/ci/bitmap_32bit_mutation.nu $root]
}

def main [scratch_root: path] {
    if $nu.os-info.name != "linux" { error make {msg: "the bitmap i686 runner must be Linux"} }
    let root = (^realpath -- $scratch_root | str trim)
    let repo = (^git rev-parse --show-toplevel | str trim | ^realpath -- $in | str trim)
    if not (outside_worktree $root $repo) {
        error make {msg: "scratch root must be outside the invoking worktree"}
    }
    let cmd = lock_command $root
    # -n fails immediately on contention. A missing flock, invalid directory or
    # any failure in the child gate must be a failure, never an implicit skip.
    let res = (do { run-external $cmd.0 ...($cmd | skip 1) } | complete)
    if ($res.stdout | is-not-empty) { print $res.stdout }
    if ($res.stderr | is-not-empty) { print --stderr $res.stderr }
    if $res.exit_code != 0 { exit $res.exit_code }
}

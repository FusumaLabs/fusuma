#!/usr/bin/env nu
# Offline input preflight only. No package build or artifact provenance is implied.

def file_record [path: string] {
    if ($path | path type) != 'file' { error make {msg: 'input must be a regular file, not a symlink'} }
    let size = (ls -ld $path | first | get size | into int)
    if $size <= 0 { error make {msg: 'input must be nonempty'} }
    let digest = (open --raw $path | hash sha256)
    if ($path | path type) != 'file' or (ls -ld $path | first | get size | into int) != $size {
        error make {msg: 'input changed while hashing'}
    }
    {bytes: $size, sha256: $digest}
}

def git_read [root: string, args: list<string>] {
    let result = (do { ^git --no-replace-objects -C $root ...$args } | complete)
    if $result.exit_code != 0 { error make {msg: 'cannot read required Git object'} }
    $result.stdout
}

# Git and inputs are trusted and stable. The approved hash and builder identity are caller claims.
export def plan [root: string, commit: string, epoch: int, lock: string, archive: string, approved_archive_sha256: string] {
    if $commit !~ '^[0-9a-f]{40}$' or $commit == ('0' | fill -a right -c '0' -w 40) or $epoch <= 0 {
        error make {msg: 'expected full nonzero lowercase commit and positive epoch'}
    }
    if $approved_archive_sha256 !~ '^[0-9a-f]{64}$' { error make {msg: 'expected lowercase SHA-256 approval'} }
    if ($root | path type) != 'dir' { error make {msg: 'Git root must be a directory'} }
    let kind = (git_read $root ['cat-file' '-t' $commit] | str trim)
    if $kind != 'commit' { error make {msg: 'source identity must name a commit'} }
    let actual_epoch = (git_read $root ['show' '-s' '--format=%ct' $commit] | str trim)
    if $actual_epoch != ($epoch | into string) { error make {msg: 'source epoch differs from commit time'} }
    let committed_lock = (git_read $root ['cat-file' 'blob' $'($commit):Cargo.lock'])
    let input_lock = (file_record $lock)
    if ($committed_lock | hash sha256) != $input_lock.sha256 { error make {msg: 'Cargo.lock differs from committed bytes'} }
    let input_archive = (file_record $archive)
    if $input_archive.sha256 != $approved_archive_sha256 { error make {msg: 'archive differs from approved digest'} }
    if $input_archive.sha256 == $input_lock.sha256 { error make {msg: 'archive and lockfile must be distinct'} }
    if (file_record $lock) != $input_lock or (file_record $archive) != $input_archive {
        error make {msg: 'input changed during preflight'}
    }
    {
        schema: 'fusuma-librem5-build-plan-v1'
        target_intent: 'pureos-librem5-phosh-aarch64'
        source_commit: $commit
        source_date_epoch: $epoch
        cargo_lock: $input_lock
        approved_vendored_archive: $input_archive
        environment: {SOURCE_DATE_EPOCH: ($epoch | into string), TZ: 'UTC'}
        package_command: ['dpkg-buildpackage' '-us' '-uc' '-b']
        verification: 'local-git-and-operator-approved-digest-only'
    }
}

def main [--root: string, --commit: string, --epoch: int, --lock: string, --archive: string, --approved-archive-sha256: string] {
    if ([$root $commit $epoch $lock $archive $approved_archive_sha256] | any {|v| $v == null }) {
        error make {msg: 'supply root, commit, epoch, lock, archive and approved archive SHA-256'}
    }
    plan $root $commit $epoch $lock $archive $approved_archive_sha256 | to json --indent 2
}

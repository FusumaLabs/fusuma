#!/usr/bin/env nu
# Inventory native CPU gallery test captures, never a visual-approval verdict.

const ROOT = (path self | path dirname | path dirname | path dirname)
const PNG = 0x[89 50 4e 47 0d 0a 1a 0a]

# Existing producers have deliberately different coverage: only the responsive
# producer supplies a narrow view, and it uses the default Fusuma dark theme.
export def capture-cases [] {
    [
        {dir: fusuma, test: 'tests::every_page_draws_in_the_fusuma_design_in_both_modes'}
        {dir: cyberdeck, test: 'tests::every_page_draws_in_the_cyberdeck_design_in_both_modes'}
        {dir: responsive, test: 'tests::the_responsive_pictures_are_written_when_asked'}
    ]
}

export def images [] {
    [
        {path: 'fusuma/fusuma-dark-Buttons.png', design: Fusuma, mode: dark, state: post-selection, width: 1024, height: 600, producer: 'tests::every_page_draws_in_the_fusuma_design_in_both_modes'}
        {path: 'fusuma/fusuma-light-Buttons.png', design: Fusuma, mode: light, state: post-selection, width: 1024, height: 600, producer: 'tests::every_page_draws_in_the_fusuma_design_in_both_modes'}
        {path: 'cyberdeck/cyberdeck-dark-Buttons.png', design: Cyberdeck, mode: dark, state: post-selection, width: 1024, height: 600, producer: 'tests::every_page_draws_in_the_cyberdeck_design_in_both_modes'}
        {path: 'cyberdeck/cyberdeck-light-Buttons.png', design: Cyberdeck, mode: light, state: post-selection, width: 1024, height: 600, producer: 'tests::every_page_draws_in_the_cyberdeck_design_in_both_modes'}
        {path: 'responsive/r-small-phone-Buttons.png', design: Fusuma, mode: dark, state: post-selection, width: 360, height: 640, producer: 'tests::the_responsive_pictures_are_written_when_asked'}
    ]
}

export def require-test [result: record, name: string] {
    if $result.exit_code != 0 { error make {msg: $'capture test failed: ($name)'} }
    let line = $'test ($name) ... ok'
    if (($result.stdout | ansi strip | lines | where {|x| $x == $line } | length) != 1) {
        error make {msg: $'expected exactly one successful capture test: ($name)'}
    }
}

# Check bounded PNG structure only; not a decoder and not evidence of visual quality.
export def verify-images [root: string] {
    images | each {|item|
        let file = ($root | path join $item.path)
        let entries = (ls -D $file)
        if (($entries | length) != 1 or ($entries | first | get type) != 'file') {
            error make {msg: $'missing or non-regular capture: ($item.path)'}
        }
        let data = (open --raw $file)
        if (($data | bytes length) < 33) { error make {msg: $'short PNG: ($item.path)'} }
        if (($data | bytes at 0..7) != $PNG or ($data | bytes at 8..15) != 0x[00 00 00 0d 49 48 44 52]) {
            error make {msg: $'invalid PNG header: ($item.path)'}
        }
        let width = ($data | bytes at 16..19 | into int --endian big)
        let height = ($data | bytes at 20..23 | into int --endian big)
        if $width != $item.width or $height != $item.height {
            error make {msg: $'wrong PNG dimensions: ($item.path)'}
        }
        $item | merge {sha256: ($data | hash sha256), scale_percent: 100, page: Buttons}
    }
}

def git-text [...args: string] {
    let r = (do { ^git -C $ROOT ...$args } | complete)
    if $r.exit_code != 0 { error make {msg: 'git source query failed'} }
    $r.stdout | str trim
}

# A fresh destination prevents old images from satisfying a missing capture.
export def run-captures [executable: string, destination: string] {
    let created = (do { ^mkdir $destination } | complete)
    if $created.exit_code != 0 { error make {msg: 'output must be a new directory with an existing parent'} }
    for case in (capture-cases) {
        let dir = ($destination | path join $case.dir)
        ^mkdir $dir
        let result = (with-env {FUSUMA_SHOWCASE_PNG: $dir, FUSUMA_SHOWCASE_PAGES: 'Buttons'} {
            hide-env -i FUSUMA_SHOWCASE_COMFORTABLE
            do { ^$executable $case.test --exact --nocapture --test-threads=1 } | complete
        })
        $result.stdout | save --raw ($destination | path join $'($case.dir).stdout.txt')
        $result.stderr | save --raw ($destination | path join $'($case.dir).stderr.txt')
        require-test $result $case.test
    }
    verify-images $destination
}

def main [binary: path, out: path, --expected-sha: string] {
    let source = (git-text rev-parse HEAD)
    if (($expected_sha | is-empty) or $expected_sha != $source or not ($source =~ '^[0-9a-f]{40}$')) { error make {msg: 'expected full source SHA must match HEAD'} }
    if (git-text status '--porcelain' '--untracked-files=normal' | is-not-empty) { error make {msg: 'source worktree must be clean'} }
    let executable = ($binary | path expand --strict)
    let exe_hash = (open --raw $executable | hash sha256)
    let lock_hash = (open --raw ($ROOT | path join Cargo.lock) | hash sha256)
    let destination = ($out | path expand)
    let captured = (run-captures $executable $destination)
    if ((git-text rev-parse HEAD) != $source or (git-text status '--porcelain' '--untracked-files=normal' | is-not-empty) or ((open --raw $executable | hash sha256) != $exe_hash) or ((open --raw ($ROOT | path join Cargo.lock) | hash sha256) != $lock_hash)) {
        error make {msg: 'source, lockfile or binary changed during capture'}
    }
    let runs = (capture-cases | each {|case| $case | merge {stdout_sha256: (open --raw ($destination | path join $'($case.dir).stdout.txt') | hash sha256), stderr_sha256: (open --raw ($destination | path join $'($case.dir).stderr.txt') | hash sha256)} })
    {schema: 1, status: 'captured-not-reviewed', source_commit: $source, lockfile_sha256: $lock_hash, executable_sha256: $exe_hash, executable_path: $executable, backend: 'native CPU Sumie test binary (caller supplied)', binary_source_binding: 'not authenticated', argv: ['--exact' '--nocapture' '--test-threads=1'], page_filter: Buttons, comfortable_override: absent, runs: $runs, captures: $captured} | to json | save ($destination | path join receipt.json)
    print $'Inventory saved in ($destination); visual review remains open.'
}

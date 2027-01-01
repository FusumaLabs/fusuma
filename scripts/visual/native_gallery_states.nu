#!/usr/bin/env nu
# Fresh native offscreen state captures; the receipt is not visual approval.
const ROOT = (path self | path dirname | path dirname | path dirname)
const PNG = 0x[89 50 4e 47 0d 0a 1a 0a 00 00 00 0d 49 48 44 52]

export def captures [] {
    mut out = []
    for design in [fusuma cyberdeck] {
        for mode in [light dark] {
            for size in [{name: narrow, width: 360, height: 640} {name: wide, width: 1024, height: 600}] {
                $out = ($out | append {path: $'($design)-($mode)-($size.name)-keyboard-field.png', design: $design, mode: $mode, state: keyboard-field, width: $size.width, height: $size.height})
            }
            $out = ($out | append {path: $'($design)-($mode)-disabled-segment.png', design: $design, mode: $mode, state: disabled-selected-component, width: 360, height: 240})
            $out = ($out | append {path: $'($design)-($mode)-selected-hover-tab.png', design: $design, mode: $mode, state: selected-hover-tab-component, width: 360, height: 240})
        }
    }
    $out
}

export def require-test [r: record, name: string] {
    let line = $'test ($name) ... ok'
    if $r.exit_code != 0 or (($r.stdout | ansi strip | lines | where {|x| $x == $line} | length) != 1) {
        error make {msg: $'expected exactly one passing test: ($name)'}
    }
}

export def verify-images [root: string] {
    captures | each {|item|
        let file = ($root | path join $item.path)
        let entry = (ls -D $file)
        if (($entry | length) != 1 or ($entry | first | get type) != 'file') { error make {msg: $'missing or nonregular ($item.path)'} }
        let data = (open --raw $file)
        if (($data | bytes length) < 33 or ($data | bytes at 0..15) != $PNG) { error make {msg: $'invalid PNG header ($item.path)'} }
        let width = ($data | bytes at 16..19 | into int --endian big)
        let height = ($data | bytes at 20..23 | into int --endian big)
        if $width != $item.width or $height != $item.height { error make {msg: $'incorrect dimensions ($item.path)'} }
        $item | merge {sha256: ($data | hash sha256)}
    }
}

export def run-captures [binary: string, out: string] {
    let created = (do { ^mkdir $out } | complete)
    if $created.exit_code != 0 { error make {msg: 'destination must be new with existing parent'} }
    for name in [gallery_keyboard_field_and_compact_navigation toolkit_disabled_selected_segment_state toolkit_selected_tab_hover_state] {
        let r = (with-env {FUSUMA_STATE_PNG: $out} { do { ^$binary $name --exact --nocapture --test-threads=1 } | complete })
        $r.stdout | save --raw ($out | path join $'($name).stdout.txt')
        $r.stderr | save --raw ($out | path join $'($name).stderr.txt')
        require-test $r $name
    }
    verify-images $out
}

def git-text [...args: string] {
    let r = (do { ^git -C $ROOT ...$args } | complete)
    if $r.exit_code != 0 { error make {msg: 'git source query failed'} }
    $r.stdout | str trim
}

def main [binary: path, out: path, --expected-sha: string] {
    let source = (git-text rev-parse HEAD)
    if (($expected_sha | is-empty) or $expected_sha != $source or not ($source =~ '^[0-9a-f]{40}$')) { error make {msg: 'expected full source SHA must match HEAD'} }
    if (git-text status '--porcelain' '--untracked-files=normal' | is-not-empty) { error make {msg: 'worktree must be clean'} }
    let exe = ($binary | path expand --strict)
    let exe_hash = (open --raw $exe | hash sha256)
    let lock_hash = (open --raw ($ROOT | path join Cargo.lock) | hash sha256)
    let dest = ($out | path expand)
    let rows = (run-captures $exe $dest)
    if ((git-text rev-parse HEAD) != $source or (git-text status '--porcelain' '--untracked-files=normal' | is-not-empty) or ((open --raw $exe | hash sha256) != $exe_hash) or ((open --raw ($ROOT | path join Cargo.lock) | hash sha256) != $lock_hash)) { error make {msg: 'source, lockfile or binary changed during capture'} }
    let runs = ([gallery_keyboard_field_and_compact_navigation toolkit_disabled_selected_segment_state toolkit_selected_tab_hover_state] | each {|name| {test: $name, stdout_sha256: (open --raw ($dest | path join $'($name).stdout.txt') | hash sha256), stderr_sha256: (open --raw ($dest | path join $'($name).stderr.txt') | hash sha256)} })
    {schema: 1, status: captured-not-reviewed, source_commit: $source, lockfile_sha256: $lock_hash, executable_sha256: $exe_hash, executable_path: $exe, backend: 'offscreen CPU Sumie', binary_source_binding: 'not authenticated', captures: $rows, runs: $runs} | to json | save ($dest | path join receipt.json)
    print 'Captures produced; image inspection remains required.'
}

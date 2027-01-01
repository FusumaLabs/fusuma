#!/usr/bin/env nu
# Fresh Cargo-bound native CPU state captures. A capture is not visual approval.
use ../visual/native_gallery_states.nu [run-captures]
const ROOT = (path self | path dirname | path join '..' '..' | path expand --strict)

export def guard [expected: string, head: string, status: string] {
    if $expected !~ '^[0-9a-f]{40}$' or $expected != $head { error make {msg: 'expected full SHA must equal checkout HEAD'} }
    if ($status | str trim | is-not-empty) { error make {msg: 'checkout must be clean'} }
}

# Cargo can emit many artifacts; accept only this test's single artifact under the fresh target.
export def selected-binary [stdout: string, source: string, target: string] {
    let matches = ($stdout | lines | where {|line| ($line | str trim | is-not-empty)} | each {|line| $line | from json } | where {|item|
        (($item.reason? | default '') == 'compiler-artifact' and ($item.target.name? | default '') == 'state_capture' and ('test' in ($item.target.kind? | default [])) and ($item.profile.test? | default false) and ($item.target.src_path? | default '') == $source and ($item.executable? | default null) != null)
    })
    if ($matches | length) != 1 { error make {msg: 'expected one state_capture test executable from Cargo'} }
    let exe = ($matches.0.executable | path expand --no-symlink)
    let target = ($target | path expand --no-symlink)
    if not ($exe | str starts-with ($target + '/')) { error make {msg: 'test executable is outside fresh target'} }
    $exe
}

def git-text [...args: string] {
    let r = (do { ^git -C $ROOT ...$args } | complete)
    if $r.exit_code != 0 { error make {msg: 'git source query failed'} }
    $r.stdout | str trim
}

def create-dir [dir: string] {
    let result = (do { ^mkdir $dir } | complete)
    if $result.exit_code != 0 { error make {msg: $'directory must be fresh with an existing parent: ($dir)'} }
}

def main [expected: string, output: path, target: path] {
    cd $ROOT
    let head = (git-text rev-parse HEAD)
    guard $expected $head (git-text status '--porcelain' '--untracked-files=all')
    let output = ($output | path expand --no-symlink)
    let target = ($target | path expand --no-symlink)
    if $output == $target or ($target | str starts-with ($output + '/')) or ($output | str starts-with ($target + '/')) { error make {msg: 'output and target must be separate directories'} }
    create-dir $output
    create-dir $target
    let lock_hash = (open --raw Cargo.lock | hash sha256)
    $env.CARGO_BUILD_JOBS = '2'
    $env.CARGO_INCREMENTAL = '0'
    $env.CARGO_TARGET_DIR = $target
    $env.CARGO_TERM_COLOR = 'never'
    $env.RUSTC_WRAPPER = ''
    $env.RUSTC_WORKSPACE_WRAPPER = ''
    let rustc = (do { ^rustc -Vv } | complete)
    let cargo = (do { ^cargo -V } | complete)
    if $rustc.exit_code != 0 or $cargo.exit_code != 0 { error make {msg: 'cannot identify Rust toolchain'} }
    $rustc.stdout | save --raw ($output | path join rustc.txt)
    $cargo.stdout | save --raw ($output | path join cargo.txt)
    let built = (do { ^cargo test --locked -p fusuma-gallery --test state_capture --no-run --message-format=json } | complete)
    $built.stdout | save --raw ($output | path join cargo-artifacts.jsonl)
    $built.stderr | save --raw ($output | path join cargo-stderr.txt)
    if $built.exit_code != 0 { error make {msg: 'fresh locked state_capture build failed'} }
    let selected = (selected-binary $built.stdout ($ROOT | path join 'examples/gallery/tests/state_capture.rs') $target)
    let item = (ls -D $selected)
    if (($item | length) != 1 or ($item | first | get type) != 'file') { error make {msg: 'Cargo-selected test executable must be a regular file'} }
    let exe = ($selected | path expand --strict)
    let target_resolved = ($target | path expand --strict)
    if not ($exe | str starts-with ($target_resolved + '/')) { error make {msg: 'resolved executable is outside fresh target'} }
    let exe_hash = (open --raw $exe | hash sha256)
    let rows = (run-captures $exe ($output | path join images))
    if ((open --raw $exe | hash sha256) != $exe_hash or (open --raw Cargo.lock | hash sha256) != $lock_hash) { error make {msg: 'binary or lockfile changed during capture'} }
    guard $expected (git-text rev-parse HEAD) (git-text status '--porcelain' '--untracked-files=all')
    let names = [gallery_keyboard_field_and_compact_navigation toolkit_disabled_selected_segment_state toolkit_selected_tab_hover_state]
    let runs = ($names | each {|name| {test: $name, stdout_sha256: (open --raw ($output | path join images $'($name).stdout.txt') | hash sha256), stderr_sha256: (open --raw ($output | path join images $'($name).stderr.txt') | hash sha256)} })
    {schema: 1, status: captured-not-reviewed, source_commit: $head, lockfile_sha256: $lock_hash, cargo_command: 'cargo test --locked -p fusuma-gallery --test state_capture --no-run --message-format=json', cargo_artifacts_sha256: (open --raw ($output | path join cargo-artifacts.jsonl) | hash sha256), executable_path: $exe, executable_sha256: $exe_hash, binary_source_binding: fresh-cargo-compiler-artifact, backend: 'offscreen CPU Sumie', captures: $rows, runs: $runs} | to json | save ($output | path join receipt.json)
    print 'Native CPU captures produced; visual and accessibility review remains required.'
}

#!/usr/bin/env nu
# Build only; the Sway session and its evidence remain separate workflow steps.
use ../linux-mobile.nu [native-linux-target]
const ROOT = (path self | path dirname | path join '..' '..' | path expand)
const TARGET = 'x86_64-unknown-linux-gnu'

def main [] {
    if $nu.os-info.name != 'linux' { error make {msg: 'native Linux build required'} }
    cd $ROOT
    let target_dir = ($ROOT | path join target mobile-headless-sway-build)
    # Includes dangling links: never remove or reuse previous output.
    if ($target_dir | path exists -n) { error make {msg: 'Sway build target directory must be fresh'} }
    let compiler = ($env.RUSTC? | default 'rustc')
    let host = (native-linux-target (do { ^$compiler -vV } | complete))
    if $host != $TARGET { error make {msg: 'Sway build needs the x86_64-unknown-linux-gnu compiler host'} }
    with-env {CARGO_TARGET_DIR: $target_dir} {
        ^nu --no-config-file scripts/linux-mobile.nu build
        if $env.LAST_EXIT_CODE != 0 { error make {msg: 'Sway showcase build failed'} }
    }
    let binary = ($target_dir | path join $TARGET release fusuma-showcase-mobile)
    if not ($binary | path exists) or ($binary | path type) != 'file' or (ls -l $binary | first | get size) == 0b {
        error make {msg: 'Sway showcase executable missing or empty'}
    }
    print $'Sway build executable: ($binary)'
}

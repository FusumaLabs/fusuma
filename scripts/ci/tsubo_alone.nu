#!/usr/bin/env nu
# ──────────────────────────────────────────────────────────────────────────────
# Fusuma — tsubo on its own
# ──────────────────────────────────────────────────────────────────────────────
# `tsubo` is published and used without Fusuma. This packs it as crates.io would get it, unpacks that outside the
# workspace and there: checks that it depends on nothing, runs its tests (the Taffy oracles too) and builds it for a
# Cortex-M0+ (no FPU, no allocator).
#
# Usage: nu scripts/ci/tsubo_alone.nu
# ──────────────────────────────────────────────────────────────────────────────

# The chip the packed crate is built for.
export const CHIP = "thumbv6m-none-eabi"

# What is wrong with the packed manifest, as a list (empty when it is fine): it may depend on nothing, and must say what
# crates.io needs to show it.
export def manifest_problems [manifest: record]: nothing -> list<string> {
    let deps = $manifest | get -o dependencies | default {} | columns
    let package = $manifest | get -o package | default {}
    let missing = ["description" "license" "repository" "readme"] | where { |k| ($package | get -o $k | default "" | is-empty) }
    ($deps | each { |d| $"depends on ($d)" }) ++ ($missing | each { |k| $"no ($k)" })
}

# The files the packed crate must carry.
export def missing_files [files: list<string>]: nothing -> list<string> {
    ["Cargo.toml" "README.md" "LICENSE" "src/lib.rs"] | where { |f| $f not-in $files }
}

# Cargo resolves relative CARGO_TARGET_DIR paths from the workspace root, where package runs.
export def target_dir [root: string, configured: any]: nothing -> string {
    $root | path join ($configured | default "target") | path expand --no-symlink
}

def main [] {
    let root = $env.CURRENT_FILE | path dirname | path join ".." ".." | path expand
    cd $root
    let target = target_dir $root ($env | get -o CARGO_TARGET_DIR)
    ^cargo package -p tsubo --allow-dirty --no-verify --quiet
    let version = open crates/tsubo/Cargo.toml | get package.version
    let version = if ($version | describe) == "string" { $version } else { open Cargo.toml | get workspace.package.version }
    let packed = $target | path join "package" $"tsubo-($version).crate"
    let dir = mktemp -d
    ^tar -xzf $packed -C $dir
    let at = $dir | path join $"tsubo-($version)"
    cd $at
    let files = glob "**/*" --no-dir | each { |f| $f | path relative-to $at }
    let problems = (manifest_problems (open Cargo.toml)) ++ (missing_files $files | each { |f| $"no ($f)" })
    if ($problems | is-not-empty) {
        for p in $problems { print -e $"tsubo packed: ($p)" }
        exit 1
    }
    # Its own target directory: nothing of the workspace is there to lean on.
    $env.CARGO_TARGET_DIR = $target | path join "tsubo-alone"
    if $CHIP not-in (^rustup target list --installed | lines | str trim) { ^rustup target add $CHIP | ignore }
    ^cargo build --quiet --target $CHIP
    ^cargo test --quiet
    cd $root
    rm -rf $dir
    print -e $"tsubo ($version) builds for ($CHIP) and passes its tests on its own"
}

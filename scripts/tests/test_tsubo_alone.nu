#!/usr/bin/env nu
# ── Fusuma · test_tsubo_alone.nu ───────────────────────────────────

use std/assert
use runner.nu *
use ../ci/tsubo_alone.nu [CHIP manifest_problems missing_files target_dir]

const FINE = { package: { description: "d", license: "MIT", repository: "r", readme: "README.md" } }

def "test tsubo alone: a manifest with no dependencies and all its fields is fine" [] {
    assert equal (manifest_problems $FINE) []
    assert equal (manifest_problems ($FINE | insert dev-dependencies { taffy: "0.15" })) []
}

def "test tsubo alone: any dependency is a problem" [] {
    assert equal (manifest_problems ($FINE | insert dependencies { fusuma-render: "0.2" })) ["depends on fusuma-render"]
}

def "test tsubo alone: a field crates.io shows may not be missing" [] {
    assert equal (manifest_problems { package: { description: "d", license: "MIT", repository: "r" } }) ["no readme"]
    assert equal (manifest_problems {} | length) 4
}

def "test tsubo alone: the licence and the readme are packed" [] {
    assert equal (missing_files ["Cargo.toml" "README.md" "LICENSE" "src/lib.rs"]) []
    assert equal (missing_files ["Cargo.toml" "README.md" "src/lib.rs"]) ["LICENSE"]
}

def "test tsubo alone: target directory follows cargo settings" [] {
    let root = $env.CURRENT_FILE | path dirname | path expand --no-symlink
    assert equal (target_dir $root null) ($root | path join "target")
    assert equal (target_dir $root "relative/build") ($root | path join "relative" "build")
    let absolute = $root | path join "elsewhere"
    assert equal (target_dir $root $absolute) $absolute
}

def "test tsubo alone: it is built for a chip with no FPU" [] {
    assert equal $CHIP "thumbv6m-none-eabi"
}

def "test tsubo alone: the quality gate runs it" [] {
    let gate = open --raw ($env.CURRENT_FILE | path dirname | path join ".." "ci" "quality_gate.nu")
    assert ($gate | str contains "tsubo_alone.nu")
}

def "test tsubo alone: layout targets compile outside workspace feature unification" [] {
    let gate = open --raw ($env.CURRENT_FILE | path dirname | path join ".." "ci" "quality_gate.nu")
    assert ($gate | str contains 'cargo clippy --locked -p tsubo -p fusuma-ui --all-targets -- -D warnings')
    assert ($gate | str contains 'for f in ["box-model" "alloc" "box-model,alloc"]')
    assert ($gate | str contains 'cargo clippy --locked -p fusuma-ui --all-targets --no-default-features --features $f -- -D warnings')
}

def main [] { run-tests }

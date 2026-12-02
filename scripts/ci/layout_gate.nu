#!/usr/bin/env nu
# ──────────────────────────────────────────────────────────────────────────────
# Fusuma — The checks to pass before a layout or toolkit commit
# ──────────────────────────────────────────────────────────────────────────────
# Formats, then runs every step and prints the ones that failed or warned. Silence (apart from the node size line) is the
# pass. The tests also run in the debug profile: integer overflow only panics there, and the release profile wraps silently.
#
# Usage: nu scripts/ci/layout_gate.nu
# ──────────────────────────────────────────────────────────────────────────────

# The steps: a name and the cargo arguments.
export def steps [] {
    let ui = [-p fusuma-ui --all-targets]
    [
        { name: "clippy workspace", args: [clippy --release --workspace --all-targets] }
        { name: "clippy fusuma ui-data", args: [clippy --release -p fusuma --features ui-data --all-targets] }
        { name: "clippy fusuma async", args: [clippy --release -p fusuma --features async --all-targets] }
        { name: "clippy ui box-model", args: [clippy --release ...$ui --features box-model] }
        { name: "clippy ui box-model,alloc", args: [clippy --release ...$ui --features "box-model,alloc"] }
        { name: "build no features", args: [build -p fusuma --no-default-features] }
        { name: "build alloc", args: [build -p fusuma --no-default-features --features alloc] }
        { name: "build layout", args: [build -p tsubo] }
        { name: "build async for the web", args: [check -p fusuma --features async --target wasm32-unknown-unknown] }
        { name: "build web", args: [check -p fusuma-showcase-web --target wasm32-unknown-unknown] }
        { name: "test release workspace", args: [test --release --workspace --no-fail-fast] }
        { name: "test release ui-data", args: [test --release -p fusuma --features ui-data --no-fail-fast] }
        { name: "test release async", args: [test --release -p fusuma --features async --test reactive_async] }
        { name: "test debug async", args: [test -p fusuma --features async --test reactive_async] }
        { name: "test release ui for a chip", args: [test --release -p fusuma-ui --no-default-features --no-fail-fast] }
        { name: "test release ui box-model", args: [test --release -p fusuma-ui --features box-model --no-fail-fast] }
        { name: "test release ui box-model,alloc", args: [test --release -p fusuma-ui --features "box-model,alloc" --no-fail-fast] }
        { name: "test debug ui box-model", args: [test -p fusuma-ui --features box-model --no-fail-fast] }
    ]
}

# What is wrong with one step's result, or null.
export def problem [result: record] {
    if $result.exit_code != 0 {
        $result.stderr | lines | where { |l| $l =~ '^(error|warning)|FAILED|panicked' } | first 5
    } else if ($result.stderr =~ '(?m)^warning') {
        $result.stderr | lines | where { |l| $l =~ '^warning' } | first 5
    } else {
        null
    }
}

def main [] {
    cargo fmt --all
    mut failed = 0
    for s in (steps) {
        let result = cargo ...$s.args | complete
        let issue = problem { exit_code: $result.exit_code, stderr: ($result.stderr + $result.stdout) }
        if $issue != null {
            $failed += 1
            print $"(ansi red)($s.name)(ansi reset)"
            $issue | each { |l| print $"  ($l)" }
        }
    }
    let nu_tests = nu scripts/tests/run_all.nu | complete
    if $nu_tests.exit_code != 0 {
        $failed += 1
        print $"(ansi red)nushell tests(ansi reset)"
    }
    let size = cargo test --release -p fusuma-ui --features box-model a_node_does_not_grow -- --nocapture | complete
    ($size.stdout + $size.stderr) | lines | where { |l| $l =~ '^Node ' } | each { |l| print $l }
    if $failed > 0 { exit 1 }
    print "GATE DONE"
}

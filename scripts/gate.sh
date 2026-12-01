#!/bin/bash
# The checks to pass before a commit. Output must be only the "Node ..." line and "GATE DONE".
cd "$(dirname "$0")/.."
cargo fmt --all
cargo clippy --release --workspace --all-targets 2>&1 | rg -A8 '^(warning|error)' | head -30
cargo clippy --release -p fusuma --features ui-data --all-targets 2>&1 | rg -A8 '^(warning|error)' | head
cargo clippy --release -p fusuma-ui --all-targets --features box-model 2>&1 | rg -A8 '^(warning|error)' | head
cargo build -p fusuma --no-default-features 2>&1 | rg -A5 '^(warning|error)'|head
cargo build -p fusuma --no-default-features --features alloc 2>&1 | rg -A5 '^(warning|error)'|head
cargo build -p fusuma-layout 2>&1 | rg -A5 '^(warning|error)'|head
cargo check -p fusuma-showcase-web --target wasm32-unknown-unknown 2>&1 | rg '^(warning|error)' -A5|head
cargo test --release --workspace --no-fail-fast 2>&1 | rg '^test .*FAILED|test result: FAILED|^error|cases differ' | head
cargo test --release -p fusuma --features ui-data --no-fail-fast 2>&1 | rg '^test .*FAILED|^error'|head -3
cargo test --release -p fusuma-ui --features box-model --no-fail-fast 2>&1 | rg '^test .*FAILED|^error'|head -3
cargo test --release -p fusuma-ui --features box-model a_node_does_not_grow -- --nocapture 2>&1 | rg 'Node '
echo GATE DONE
cargo test -p fusuma-ui --features box-model --no-fail-fast 2>&1 | rg "^test .*FAILED|panicked" | head -3
cargo test --release -p fusuma-ui --features box-model,alloc --no-fail-fast 2>&1 | rg "^test .*FAILED|panicked|^error" | head -3; cargo clippy --release -p fusuma-ui --all-targets --features box-model,alloc 2>&1 | rg -A6 "^(warning|error)"

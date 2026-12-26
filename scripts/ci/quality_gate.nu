#!/usr/bin/env nu
# ──────────────────────────────────────────────────────────────────────────────
# Fusuma — Quality gate
# ──────────────────────────────────────────────────────────────────────────────
# The same sequence locally (`just check-all`), in CI, in the nightly dependency
# update and before a bump:
#   1. cargo fmt --check
#   2. cargo clippy (workspace, all targets, -D warnings)
#   3. cargo test --workspace
#   4. cargo doc with warnings as errors (broken intra-doc links fail docs.rs)
#   5. versions agree (Cargo.toml == EXTRA_MANIFESTS)
#   6. no unused dependencies (cargo machete, installed when missing)
#   7. nushell script tests
# Project-specific steps (a wasm build, a web bundle, …) go in as extra run_step
# calls — one place, so every caller gets them.
#
# Usage: nu scripts/ci/quality_gate.nu [--skip-fmt] [--skip-test] [--skip-nu]
# ──────────────────────────────────────────────────────────────────────────────

def run_step [label: string, cmd: closure]: nothing -> bool {
    print $"(ansi cyan)▶(ansi reset) ($label)"
    let r = (do $cmd | complete)
    if $r.exit_code == 0 {
        print $"(ansi green)  ✔ ok(ansi reset)"
        true
    } else {
        print $"(ansi red)  ✗ failed(ansi reset)"
        if ($r.stdout | str trim | is-not-empty) { print $r.stdout }
        if ($r.stderr | str trim | is-not-empty) { print $r.stderr }
        false
    }
}

def main [--skip-fmt, --skip-test, --skip-nu] {
    print $"(ansi cyan)══ Fusuma — Quality Gate ══(ansi reset)"
    mut ok = true
    if not $skip_fmt {
        $ok = (run_step "cargo fmt --all -- --check" { cargo fmt --all -- --check }) and $ok
    }
    $ok = (run_step "cargo clippy --workspace --all-targets -- -D warnings" {
        cargo clippy --workspace --all-targets --all-features -- -D warnings
    }) and $ok
    # Users may turn the default features off: the library alone must still build clean. (The oracle sumie is tested
    # against, `vello-oracle`, is Vello's with `std`.)
    $ok = (run_step "cargo clippy --lib --no-default-features -- -D warnings" {
        cargo clippy --lib --no-default-features --workspace --exclude vello-oracle -- -D warnings
    }) and $ok
    # Isolate layout packages from workspace feature unification, including test targets.
    $ok = (run_step "tsubo and toolkit: default layout targets" {
        cargo clippy --locked -p tsubo -p fusuma-ui --all-targets -- -D warnings
    }) and $ok
    for f in ["box-model" "alloc" "box-model,alloc"] {
        $ok = (run_step $"toolkit layout targets with ($f)" {
            cargo clippy --locked -p fusuma-ui --all-targets --no-default-features --features $f -- -D warnings
        }) and $ok
    }
    # One step each: `complete` takes one external command, not a loop of them.
    for f in ["" "alloc" "fonts" "alloc,icons,fonts" "text" "text,icons,png" "gpu,png"] {
        $ok = (run_step $"sumie with the features '($f)' alone" {
            cargo clippy -p sumie --all-targets --no-default-features --features $f -- -D warnings
        }) and $ok
    }
    $ok = (run_step "embedded platform on other architectures (RISC-V, Cortex-M0+/M4F, bare-metal ARM64)" {
        nu scripts/ci/embedded_matrix.nu
    }) and $ok
    $ok = (run_step "tsubo on its own: packed, no dependencies, its tests, a Cortex-M0+" {
        nu scripts/ci/tsubo_alone.nu
    }) and $ok
    $ok = (run_step "vector text for a chip: the text engine without std" {
        cargo clippy --lib --no-default-features -p fusuma-text -- -D warnings
    }) and $ok
    if not $skip_test {
        # Separate invocations prevent workspace feature unification from enabling alloc in the chip build.
        $ok = (run_step "sumie chip tests: no alloc" {
            cargo test --release -p sumie --no-default-features --lib --test chip --test frame_contract
        }) and $ok
        $ok = (run_step "sumie chip tests: bitmap fonts and icons, no alloc" {
            cargo test --release -p sumie --no-default-features --features fonts,icons --lib --test chip --test frame_contract
        }) and $ok
        # Keep opt-in bitmap decoding separate from feature-unified workspace tests.
        $ok = (run_step "sumie bitmap color CPU tests" {
            cargo test -p sumie --no-default-features --features bitmap-color --lib --test bitmap_color
        }) and $ok
        $ok = (run_step "sumie PNG alone does not enable bitmap glyphs" {
            cargo test -p sumie --no-default-features --features text,png --lib regression_png_alone_does_not_enable_bitmap_glyphs
        }) and $ok
        $ok = (run_step "sumie text-profile correctness matrix (profile on/off, bitmap on/off)" {
            nu scripts/ci/text_profile_gate.nu
        }) and $ok
        $ok = (run_step "cargo test --workspace" { cargo test --workspace --all-features }) and $ok
    }
    $ok = (run_step "cargo doc (warnings are errors)" {
        # The web host is empty off wasm, so its links resolve only there (as on docs.rs).
        with-env { RUSTDOCFLAGS: "-D warnings" } {
            ^bash -c "cargo doc --no-deps --all-features --workspace --exclude fusuma-platform-web --quiet && cargo doc --no-deps -p fusuma-platform-web --target wasm32-unknown-unknown --quiet"
        }
    }) and $ok
    $ok = (run_step "versions agree" { nu scripts/ci/check_versions.nu }) and $ok
    $ok = (run_step "layers: renderer does not depend on toolkit" { nu scripts/ci/layers.nu }) and $ok
    $ok = (run_step "unused dependencies (cargo machete)" {
        nu scripts/tools.nu ensure cargo-machete
        cargo machete
    }) and $ok
    if not $skip_nu {
        $ok = (run_step "nushell tests" { nu scripts/tests/run_all.nu }) and $ok
    }
    if not $ok {
        print $"(ansi red)✗ Quality gate FAILED(ansi reset)"
        exit 1
    }
    print $"(ansi green)✔ Quality gate passed(ansi reset)"
}

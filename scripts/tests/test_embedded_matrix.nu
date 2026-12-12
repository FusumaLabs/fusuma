#!/usr/bin/env nu
# ── Fusuma · test_embedded_matrix.nu ───────────────────────────────

use std/assert
use runner.nu *
use ../ci/embedded_matrix.nu [MATRIX build_args missing_targets]

def "test embedded matrix: one cargo build per entry, for the right package target and features" [] {
    let a = build_args { target: "thumbv7em-none-eabihf", features: "rgba8" }
    assert equal $a ["build" "-p" "fusuma-platform-embedded" "--features" "rgba8" "--target" "thumbv7em-none-eabihf"]
    let i = build_args { target: "thumbv6m-none-eabi", features: "" }
    assert equal $i ["build" "-p" "fusuma-platform-embedded" "--target" "thumbv6m-none-eabi"]
    let c = build_args { target: "thumbv6m-none-eabi", features: "", package: "fusuma-cells" }
    assert equal $c ["build" "-p" "fusuma-cells" "--target" "thumbv6m-none-eabi"]
}

def "test embedded matrix: the text UI cells build for the smallest chips" [] {
    let cells = $MATRIX | where { |e| ($e.package? | default "") == "fusuma-cells" } | get target
    assert ("thumbv6m-none-eabi" in $cells)
    assert ("riscv32imac-unknown-none-elf" in $cells)
}

def "test embedded matrix: RGBA8 and run-time text are built for a chip and nothing names Vello" [] {
    assert ($MATRIX | any { |e| ($e.features | str contains "rgba8") })
    assert ($MATRIX | any { |e| ($e.features | str contains "text") })
    assert ($MATRIX | all { |e| not ($e.features | str contains "vello") })
}

def "test embedded matrix: every claimed architecture family is covered" [] {
    let targets = $MATRIX | get target | uniq
    for want in ["riscv32" "thumbv7em" "thumbv6m" "aarch64"] {
        assert ($targets | any { |t| $t | str starts-with $want }) $"no target for ($want)"
    }
}

def "test embedded matrix: only the missing targets are installed" [] {
    let m = [{ target: "a", features: "" } { target: "b", features: "" } { target: "a", features: "x" }]
    assert equal (missing_targets $m ["b"]) ["a"]
    assert equal (missing_targets $m ["a" "b"]) []
    assert equal (missing_targets [] ["a"]) []
}

def "test embedded matrix: the facade is built without its defaults, which need std" [] {
    let a = build_args { target: "thumbv6m-none-eabi", features: "", package: "fusuma", bare: true }
    assert ("--no-default-features" in $a)
    assert equal ($a | first) "build"
    let b = build_args { target: "thumbv6m-none-eabi", features: "" }
    assert ("--no-default-features" not-in $b)
    assert ($MATRIX | any { |e| ($e.package? | default "") == "fusuma" and ($e.bare? | default false) })
}

def "test embedded matrix: sumie builds for a Cortex-M0+, RISC-V without atomics and the web" [] {
    let sumie = $MATRIX | where { |e| ($e.package? | default "") == "sumie" } | get target
    for want in ["thumbv6m-none-eabi" "riscv32imc-unknown-none-elf" "wasm32-unknown-unknown"] {
        assert ($want in $sumie) $"sumie is not built for ($want)"
    }
}

def main [] { run-tests }

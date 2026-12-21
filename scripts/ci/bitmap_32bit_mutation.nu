#!/usr/bin/env nu
# Run only on a pre-provisioned Linux i686-capable machine with locked Cargo
# dependencies cached. No installation, network access, cleanup or owner-tree
# mutation. All generated files and build artifacts remain under scratch-root.
# Usage: nu scripts/ci/bitmap_32bit_mutation.nu /absolute/existing/scratch-root
use bitmap_32bit.nu [commands passed]

const TARGET = "i686-unknown-linux-gnu"
const NEED_KIB = 16777216 # 16 GiB
const GUARD = "if extent.is_none_or(|bytes| bytes > usize::MAX as u64) {"
const SENTINEL = "cpu::text::bitmap::tests::regression_32_bit_strike_extent_guard_on_fixture_fonts"

export def free_kib [df: string]: nothing -> int {
    let rows = ($df | lines | parse --regex '\s+(?<free>[0-9]+)\s+[0-9]+%\s+')
    if ($rows | length) != 1 { error make {msg: "cannot determine available filesystem space"} }
    $rows.0.free | into int
}

# Each mutant skips precisely one format's guard, leaving the other intact.
export def mutate [source: string, format: string]: nothing -> string {
    if $format not-in [Sbix Cbdt] { error make {msg: "unknown bitmap format"} }
    if ($source | split row $GUARD | length) != 2 { error make {msg: "expected exactly one extent guard"} }
    let replacement = $"if format != BitmapFormat::($format) " + "&& extent.is_none_or(|bytes| bytes > usize::MAX as u64) {"
    $source | str replace $GUARD $replacement
}

# Require the dependency's own overflow and this exact failed test. The sentinel
# deliberately catches its own overflow first, so that message alone is not proof.
export def mutant_failed [result: record, format: string]: nothing -> bool {
    if $format not-in [Sbix Cbdt] { return false }
    let file = if $format == "Sbix" { "generated_sbix.rs" } else { "generated_cblc.rs" }
    (
        $result.exit_code != 0
        and ($result.stdout | str contains $"test ($SENTINEL) ... FAILED")
        and ($result.stdout | str contains "attempt to add with overflow")
        and ($result.stdout | str contains $file)
        and ($result.stdout | str contains "read-fonts-0.46.0")
    )
}

def output [result: record] {
    if ($result.stdout | is-not-empty) { print $result.stdout }
    if ($result.stderr | is-not-empty) { print --stderr $result.stderr }
}

def preflight [scratch: string] {
    let space = (do { ^df -Pk $scratch } | complete)
    if $space.exit_code != 0 { error make {msg: "df failed"} }
    let free = free_kib $space.stdout
    if $free < $NEED_KIB { error make {msg: $"need 16 GiB free; found ($free) KiB"} }
    let installed = (do { ^rustup target list --installed } | complete)
    if $installed.exit_code != 0 or not ($TARGET in ($installed.stdout | lines | each {|x| $x | str trim })) {
        error make {msg: $"($TARGET) is not preinstalled; no toolchains are downloaded"}
    }
    let source = ($scratch | path join "runner-probe.rs")
    let binary = ($scratch | path join "runner-probe")
    r#'fn main() {
    assert_eq!(usize::BITS, 32, "must execute as a 32-bit process");
    std::panic::set_hook(Box::new(|_| {}));
    let checked = std::panic::catch_unwind(|| {
        std::hint::black_box(usize::MAX) + std::hint::black_box(8usize)
    });
    assert!(checked.is_err(), "overflow checks must be enabled");
    println!("bitmap-32bit-runner: 32-bit, overflow checks on");
}'# | save $source
    let compile = (do { ^rustc --target $TARGET -Coverflow-checks=yes $source -o $binary } | complete)
    if $compile.exit_code != 0 { output $compile; error make {msg: "32-bit compile/link preflight failed"} }
    let probe = (do { run-external $binary } | complete)
    if $probe.exit_code != 0 or ($probe.stdout | str trim) != "bitmap-32bit-runner: 32-bit, overflow checks on" {
        output $probe
        error make {msg: "32-bit executable or overflow-check preflight failed"}
    }
    print $"preflight: ($free) KiB free; ($TARGET) compiled, linked and executed with overflow checks"
    ^rustc -vV
    ^cargo --version
}

def full_gate [work: string] {
    let res = (do { cd $work; ^nu scripts/ci/bitmap_32bit.nu } | complete)
    output $res
    if $res.exit_code != 0 or not ($res.stdout | str contains "32-bit bitmap CPU gate passed;") {
        error make {msg: "baseline/final full 32-bit bitmap gate failed"}
    }
}

def sentinel [work: string]: nothing -> record {
    let cmd = ((commands | where ignored == true | first).command)
    do { cd $work; run-external $cmd.0 ...($cmd | skip 1) } | complete
}

def main [scratch_root: path] {
    $env.RUSTUP_AUTO_INSTALL = "0"
    $env.CARGO_NET_OFFLINE = "true"
    $env.CARGO_BUILD_JOBS = "2"
    $env.CARGO_ENCODED_RUSTFLAGS = "-Coverflow-checks=yes"
    # Resolve symlinks before excluding the invoking worktree. Never overwrite an
    # existing directory: mktemp creates a unique owned directory and we retain it.
    let root = (^realpath -- $scratch_root | str trim)
    let repo = (^git rev-parse --show-toplevel | str trim | ^realpath -- $in | str trim)
    if $root == $repo or ($root | str starts-with $"($repo)/") {
        error make {msg: "scratch root must be outside the invoking worktree"}
    }
    let work = (^mktemp -d $"--tmpdir=($root)" eng13-bitmap-32bit.XXXXXXXX | str trim)
    print $"owned scratch retained at ($work)"
    preflight $work
    let archived = (do { ^git archive --format=tar HEAD | ^tar -xf - -C $work } | complete)
    if $archived.exit_code != 0 { output $archived; error make {msg: "git archive failed"} }
    $env.CARGO_TARGET_DIR = ($work | path join target)
    print $"testing committed tree (^git rev-parse HEAD | str trim)"
    let file = ($work | path join crates sumie src cpu text bitmap.rs)
    let original = open --raw $file
    # Refuse drift before any long build or source edit.
    for format in [Sbix Cbdt] { mutate $original $format | ignore }
    full_gate $work
    for format in [Sbix Cbdt] {
        let mutant = mutate $original $format
        $mutant | save --raw --force $file
        let res = (try { sentinel $work } catch {|err| {stdout: "", stderr: ($err | debug), exit_code: 1} })
        # Restoration is always attempted before interpreting any test result.
        $original | save --raw --force $file
        output $res
        if not (mutant_failed $res $format) { error make {msg: $"($format) mutant did not fail at its read-fonts overflow"} }
        let green = sentinel $work
        output $green
        if $green.exit_code != 0 or not (passed $green.stdout $SENTINEL) {
            error make {msg: $"($format) guard was not restored to an exact one-test green"}
        }
        print $"($format) mutant caught; restored sentinel green"
    }
    full_gate $work
    print $"32-bit bitmap guard mutation gate passed; scratch retained at ($work)"
}

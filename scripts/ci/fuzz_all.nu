#!/usr/bin/env nu
# ──────────────────────────────────────────────────────────────────────────────
# Fusuma — Fuzz every cargo-fuzz target for a while (nightly toolchain)
# ──────────────────────────────────────────────────────────────────────────────
# New targets are picked up automatically in both fuzz projects. Stops at the first
# crash; the reproducer is in that project's artifacts/<target>/. The chip project is separate
# because the desktop fuzz project's dependencies enable sumie's alloc feature.
#
# cargo-fuzz needs nightly, and a nightly regression in any dependency would stop
# fuzzing altogether. So when the latest nightly cannot *build* the targets, the
# run falls back to an older nightly (FALLBACK_DAYS ago) and says so. A crash
# while fuzzing still fails the run.
#
# Usage: nu scripts/ci/fuzz_all.nu [--secs 60]
# ──────────────────────────────────────────────────────────────────────────────

# How many days back the fallback nightlies are.
export const FALLBACK_DAYS = [7 14]

# The toolchains to try, newest first: nightly, then nightly-YYYY-MM-DD fallbacks.
export def toolchains [today: datetime] {
    ["nightly" ...($FALLBACK_DAYS | each {|d| $"nightly-(($today - ($d * 1day)) | format date '%Y-%m-%d')" })]
}

export const FUZZ_DIRS = ["fuzz" "fuzz/chip"]

export def fuzz_args [toolchain: string, dir: string, target: string, secs: int] {
    [$"+($toolchain)" fuzz run $target --fuzz-dir $dir -- $"-max_total_time=($secs)"]
}

# The first toolchain that builds every fuzz target, installing dated ones on demand.
def pick_toolchain [] {
    for tc in (toolchains (date now)) {
        if $tc != "nightly" {
            print -e $"(ansi yellow)⚠(ansi reset) falling back to ($tc)"
            ^rustup toolchain install $tc --profile minimal --no-self-update
        }
        mut all_built = true
        for dir in $FUZZ_DIRS {
            let built = ^cargo $"+($tc)" fuzz build --fuzz-dir $dir | complete
            if $built.exit_code != 0 {
                $all_built = false
                print -e ($built.stderr | lines | where {|l| $l =~ '^error' } | first 5 | str join "\n")
                break
            }
        }
        if $all_built { return $tc }
    }
    print -e $"(ansi red)✗(ansi reset) no nightly in (toolchains (date now)) builds the fuzz targets"
    exit 1
}

def main [--secs: int = 60] {
    let tc = pick_toolchain
    print $"toolchain=($tc)"
    for dir in $FUZZ_DIRS {
        let targets = ^cargo $"+($tc)" fuzz list --fuzz-dir $dir | lines | where {|l| $l | is-not-empty }
        if ($targets | is-empty) { print -e $"no fuzz targets in ($dir)"; exit 1 }
        for t in $targets {
            print -e $"(ansi cyan)▶(ansi reset) ($dir)/($t) for ($secs)s on ($tc)"
            ^cargo ...(fuzz_args $tc $dir $t $secs)
            if $env.LAST_EXIT_CODE != 0 { exit $env.LAST_EXIT_CODE }
        }
    }
}

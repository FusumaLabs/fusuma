#!/usr/bin/env nu
# ──────────────────────────────────────────────────────────────────────────────
# Fusuma — Our layout against Taffy on random containers
# ──────────────────────────────────────────────────────────────────────────────
# The flex and grid oracles, and the one of `tsubo`'s own tree walk, with a new seed (the date, unless one is given) and ten times the cases of a normal run.
#
# Usage: nu scripts/ci/oracle.nu [--seed 12345]
# ──────────────────────────────────────────────────────────────────────────────

# The seed to use: the one given, else the date as YYYYMMDD.
export def seed [given: string, today: datetime] {
    if ($given | str trim | is-empty) { $today | format date '%Y%m%d' } else { $given | str trim }
}

def main [--seed: string = ""] {
    let s = seed $seed (date now)
    print $"seed ($s)"
    $env.ORACLE_SEED = $s
    $env.ORACLE_CASES = "200000"
    cargo test --release -p fusuma-ui --features "box-model,alloc" --test flex_oracle --test grid_oracle
    cargo test --release -p tsubo --test taffy_oracle --test wrap_oracle --test walk
}

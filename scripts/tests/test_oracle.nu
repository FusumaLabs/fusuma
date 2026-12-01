#!/usr/bin/env nu
# ── Fusuma · test_oracle.nu ───────────────────────────────────────────────

use std/assert
use runner.nu *
use ../ci/oracle.nu [seed]

def "test oracle: the seed defaults to the date" [] {
    assert equal (seed "" ("2026-03-09T00:00:00Z" | into datetime)) "20260309"
}

def "test oracle: a given seed wins" [] {
    assert equal (seed " 777 " (date now)) "777"
}

def main [] { run-tests }

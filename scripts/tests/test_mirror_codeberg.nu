#!/usr/bin/env nu
# ── Fusuma · test_mirror_codeberg.nu ──────────────────────────────

use std/assert
use ../ci/mirror_codeberg.nu [basic]

def "test mirror: the authorization is user:token in base64" [] {
    assert equal (basic "u" "t") "dTp0"
    assert equal (basic "sorinirimies" "x") "c29yaW5pcmltaWVzOng="
}

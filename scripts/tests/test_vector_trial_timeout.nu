#!/usr/bin/env nu
# Real timeout and owned non-GPU processes only; no rendering, Cargo, or benchmark.
use std/assert
use ../bench/dynamic_vector.nu [verify-timeout run-child completed]

verify-timeout
let dir = ($'/tmp/sumie/vector-timeout-(random uuid)' | path expand)
mkdir $dir
let executable = ($dir | path join 'stubborn')
'#!/bin/sh
trap "" TERM
/bin/sleep 12 &
echo "$$ $!"
wait
echo SURVIVED
' | save $executable
^chmod +x $executable
let sha = (open --raw $executable | hash sha256)
let receipt = (run-child $executable $sha [] {} 1 ($dir | path join receipt.json))
assert ($receipt.exit_code in [124 137 -9])
let pids = ($receipt.stdout | str trim | split row ' ')
assert equal ($pids | length) 2
for pid in $pids {
    assert ($pid =~ '^\d+$')
    let alive = (do { ^/bin/kill -0 $pid } | complete)
    assert ($alive.exit_code != 0)
}
assert (try { completed $receipt; false } catch { true })
let saved = (open ($dir | path join receipt.json))
assert equal $saved.exit_code $receipt.exit_code
assert equal $saved.binary_sha256 $sha

# A counterfeit timeout that simply succeeds must not pass the runtime probe.
let fakebin = ($dir | path join fakebin); mkdir $fakebin
let fake = ($fakebin | path join timeout)
'#!/bin/sh
exit 0
' | save $fake
^chmod +x $fake
assert (with-env {PATH: ([$fakebin] | append ($env.PATH | split row (char esep)))} { try { verify-timeout; false } catch { true } })
print $'PASS: real timeout failure and owned process teardown; raw receipt at ($dir)'

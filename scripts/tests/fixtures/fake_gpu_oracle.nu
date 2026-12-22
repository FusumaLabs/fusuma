#!/usr/bin/env nu
# Fake prebuilt gpu_pages executable for receipt runner tests. No GPU or Cargo.
let sumie = 'FUSUMA_ORACLE_ADAPTER_SUMIE=AdapterInfo { name: "llvmpipe", device_type: Cpu, driver: "Mesa", driver_info: "fake", backend: Vulkan }'
let vello = 'FUSUMA_ORACLE_ADAPTER_VELLO=AdapterInfo { name: "llvmpipe", device_type: Cpu, driver: "Mesa", driver_info: "fake", backend: Vulkan }'
print 'fake oracle stdout'
match $env.FAKE_ORACLE_CASE {
    'pass' => { print -e $"($sumie)\n($vello)\nFUSUMA_ORACLE_RESULT=PASS" }
    'different-device' => { print -e $"($sumie)\n($vello | str replace 'name: "llvmpipe"' 'name: "other"')\nFUSUMA_ORACLE_RESULT=PASS" }
    'skip' => { print -e 'FUSUMA_ORACLE_RESULT=SKIP' }
    'partial-skip' => { print -e $"($sumie)\nFUSUMA_ORACLE_RESULT=SKIP" }
    'nonzero' => { print -e $"($sumie)\n($vello)\nFUSUMA_ORACLE_RESULT=PASS"; exit 23 }
    'missing' => { print -e $"($sumie)\n($vello)" }
    'no-adapter' => { print -e 'FUSUMA_ORACLE_RESULT=PASS' }
    'malformed' => { print -e $"($sumie)\nFUSUMA_ORACLE_ADAPTER_VELLO=bad\nFUSUMA_ORACLE_RESULT=PASS" }
    'duplicate' => { print -e $"($sumie)\n($vello)\nFUSUMA_ORACLE_RESULT=PASS\nFUSUMA_ORACLE_RESULT=SKIP" }
    'duplicate-adapter' => { print -e $"($sumie)\n($sumie)\n($vello)\nFUSUMA_ORACLE_RESULT=PASS" }
    'impossible-skip' => { print -e $"($sumie)\n($vello)\nFUSUMA_ORACLE_RESULT=SKIP" }
    'stdout-marker' => { print 'FUSUMA_ORACLE_RESULT=SKIP'; print -e $"($sumie)\n($vello)\nFUSUMA_ORACLE_RESULT=PASS" }
    _ => { exit 3 }
}

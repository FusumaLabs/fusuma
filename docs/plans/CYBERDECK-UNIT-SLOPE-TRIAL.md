# Cyberdeck hatch negative-unit slope trial — rejected

On the matched List workload, instrumented `Cells::line` calls suggested a more specific target than the earlier `Cells::line` samples. A disposable atomic-counter build counted `slope.dydx` before the per-chunk rejection checks: in the cumulative dark test (four rounds plus warmup and replay), 147,626 negative-unit, 16,706 positive-unit, 22,196 steep and 5,969 other calls. With the hatch body suppressed in the same diagnostic, the counts were 86, 16,706, 21,986 and 5,129 respectively. This is a count of **calls**, not executed `cut` invocations or time, and the atomic instrumentation perturbs execution. It includes both preference variants and setup/replay. Suppressing hatch changes pixels; it was used only to localize work, not as an optimization.

The disposable trial added a `Cells::line` cut arm for exactly `-(1 << 32)` in 32.32 arithmetic: replace `fixed(at - p.0, m)` with `(at - p.0).wrapping_neg()`, preserving the existing clamp. It did not repeat the rejected same-column shortcut or row-cache branch split. The production change was **reverted** after the A/B failed to show a replicated meaningful gain. The disposable diff is `/tmp/sumie/hatch-unit-slope/trial.patch`, SHA-256 `d071f3160842f5f91de9e63e06d50352af0154e8d7b8db78316f187332e2c083`.

## Matched measurement

The source was `57bef8414289619c6163cf6cf5e6829908c68d3b` plus the one trial diff. Baseline and trial were built separately with `CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/tmp/sumie/astra-final-target cargo test --release --offline --locked -p vello-oracle --test cyberdeck_list_profile --no-run --message-format=json`; local sources were touched after instrumentation was removed to prevent stale shared-target artifacts. Saved binary SHA-256: baseline `902cadddd096f3d045c834523168ce276bc58b58103741fb26510bb09e8f343d`, trial `cc429292f76f5cf85e5ff95e8b70981e69539feb5216e66c95cce3404859c2bc`. Each process executed exactly one `cyberdeck_list_pattern_preference_paired` test with `FUSUMA_LIST_SAMPLES=500`, 1,000 observations per engine/preference/theme, in baseline/trial/trial/baseline order. Test-internal ordering balances the engines and pattern preferences. Each measurement includes the full invalidated frame and one pixel probe; invalidate, snapshots and geometry/replay scans are excluded.

All four named tests passed their before/after geometry, per-engine replay and cross-engine gallery tolerances. The separately written full 1024×600 RGBA snapshots matched byte-for-byte across all four processes for each engine/theme/preference. This is full-frame parity **for this workload**, not proof of RGB565, arbitrary clipping or no-alloc equivalence. Those additional controls and mutation checks were not run because the performance trial was rejected.

For Sumie pattern-on frames, per-process p50 / p95 / p99 in microseconds were:

| Order | Dark | Light |
|---|---|---|
| baseline 1 | 548.959 / 560.875 / 599.833 | 553.125 / 564.292 / 570.833 |
| trial 1 | 553.500 / 565.500 / 615.084 | 555.250 / 565.166 / 573.792 |
| trial 2 | 553.917 / 564.500 / 580.875 | 555.500 / 565.958 / 580.583 |
| baseline 2 | 558.250 / 579.917 / 603.500 | 558.666 / 571.292 / 606.750 |

Baseline also drifted between the outer processes, so the numbers cannot attribute small differences to the branch; no stable improvement is demonstrated. Pattern-off medians were 299.583/303.209 µs dark for baseline and 299.459/299.750 µs for trial; other engine and tail figures and every raw observation are in the logs. This is not a general Sumie/Vello ranking, a retained-damage benchmark, a physical display measurement, or an AC-vs-battery comparison.

Apple M4 Pro, macOS, Rust 1.100.0; AC attached and battery at 80% before and after, with no thermal/performance warning recorded (`pmset -g therm` does not report an actual temperature). No cargo/rustc/GPU test was observed before timing or between processes; disk remained above 42 GiB. Raw build logs, instrumentation counts, snapshots, binary hashes and timing logs are under `/tmp/sumie/hatch-unit-slope/` and are local diagnostic evidence, not release artifacts. Further work should profile *executed cuts and their cost*, or a different coverage bottleneck; the negative-unit call count alone did not justify this added branch.

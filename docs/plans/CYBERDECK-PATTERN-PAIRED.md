# Cyberdeck List preference A/B

`cyberdeck_list_pattern_preference_paired` is an ignored, same-process CPU diagnostic in `crates/vello-oracle/tests/cyberdeck_list_profile.rs`. It alternates the actual gallery preference `Msg::Patterns(1)` off/on separately for Sumie and Vello, balancing both pattern and engine order. It retains separate scenes, identical base theme after masking hatch/dot fields, and checks every node ID/rectangle rather than relying on a geometry hash. The control confirms the preference actually changes Sumie pixels. The preference changes hatch and dots together; this is **not** a hatch-only intervention or a cache A/B. The earlier, separate paint-body isolation of hatch and dots and its limitations are in `ENGINE-COMPARISON.md` under R1.

Each engine/variant has full-frame exact self-comparisons before and after timing. Sumie/Vello use the existing gallery oracle's mean < 1 and flat <= 8 bounds per variant before and after; they are not byte-exact to each other. Each full invalidation is timed through `Showcase::frame` and one pixel probe, with invalidate outside; layout setup, full scans, logging and statistics are outside. Raw nanoseconds are emitted with theme, round, engine, slot and variant. Nearest-rank p50/p95/p99 are reported only at >=1,000 observations per engine/variant (500 rounds); short smoke tests explicitly say unavailable. This is neither cold-start, incremental damage, retained rendering, GPU presentation, physical screen latency nor independent font shaping evidence. Same-process ordering reduces, but does not eliminate, thermal, cache and order effects. Source revision and host text are operator-supplied assertions, not attestation.

On an otherwise idle machine, build once with locked dependencies, then run the saved test binary directly, e.g.:

```text
FUSUMA_LIST_REV=<full-commit> FUSUMA_LIST_HOST='<host and rustc>' FUSUMA_LIST_SAMPLES=500 \
  <cyberdeck_list_profile-binary> cyberdeck_list_pattern_preference_paired \
  --exact --ignored --nocapture --test-threads=1
```

Keep raw logs, source and binary identity, host power/OS/toolchain, and any background activity. Repeat independent runs before claiming a stable benefit. Do not compare directly with the former separate-process matched frame sweep or conflate the preference with the raster endpoint cache.

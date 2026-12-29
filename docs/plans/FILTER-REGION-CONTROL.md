# Group-shadow region control

The 2026-12-29 effect audit compares a synthetic full-surface group-shadow layer with a tighter caller-supplied group rectangle. A source scan found `push_filter_layer` in renderer implementations and tests, but no production toolkit group-shadow call that can be tightened. Ordinary box shadows and frost use different paths. The audit is therefore not evidence of a current full-surface widget allocation. No automatic planner or renderer behavior is introduced here.

`crates/sumie/tests/filter_region.rs` provides a reusable CPU RGBA8 full-vs-tight control. The caller knows the *complete* painted foreground bounds and uses them as the tight group rectangle; the renderer supplies its own filter reach. The nonignored test compares every pixel across full and tight bounds and fresh versus reused renderer state for changing, clipped, transparent and edge-crossing shapes. It clears and redraws every frame: it does **not** establish retained partial-damage correctness, retry behavior, RGB565 fallback, GPU equivalence, or a general filter bounds rule.

The ignored diagnostic times the same 1024×600 group shadow as a full invalidation, with warm buffers, alternating ABBA/BAAB order, raw nanoseconds and full-frame parity checks outside the timed interval. It includes clear and layer rendering; no copy to a window or physical presentation. Run on an exclusively idle host with recorded source SHA, process load, power and thermal state:

```sh
CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/tmp/sumie/astra-final-target \
  cargo test --release --offline --locked -p sumie --features alloc --test filter_region \
  full_vs_tight_group_shadow_cpu -- --ignored --exact --nocapture --test-threads=1
```

Run the named nonignored regression first and verify `running 1 test`; verify that the two benchmark vectors each have 40 samples per 20 rounds. Compare balanced independent runs, not the two audit sessions as an A/B. Effect bounds for transforms, nested filters, backdrop dependencies, old/new damage, failure/retry and the actual GPU kernel support still require separate specification and tests before automatic narrowing is safe.

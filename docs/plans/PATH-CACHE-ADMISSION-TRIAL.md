# Experimental path-cache admission

`gpu-admission-trial` compiles an experimental policy; it is **off by default at runtime**. Call `Gpu::set_path_cache_admission_trial(true)` to evaluate it. A successfully drawn cache miss records a path-and-stroke fingerprint in a bounded 256-set, seven-way probation table with two candidate sets per fingerprint. A repeat frees its slot for another candidate. A full set rotates its replacement slot after 31 full misses; occupancy can decrease, so receipts account for promotions. A later miss with the same fingerprint is eligible for the existing retained coverage cache. First encounters still use the same path coverage and atlas staging as the normal renderer: this is **not** transient GPU atlas storage, does not reduce atlas allocations, and does not avoid first-use rasterization. A repeated path is rasterized twice before subsequent hits. Translation through the renderer's offset does not change identity; path coordinates and stroke do.

The table holds 1,792 full 64-bit fingerprints plus occupancy, rotation and alternation bytes (15,104 logical bytes excluding profiling and allocator overhead). Fingerprint or set collisions can cause mistaken promotion or lost promotion, affecting performance only: the existing retained cache compares the **full path and stroke** before every hit. No general promise is made for cycling sets larger than the table or adversarial hash collisions. Disabling or re-enabling clears observations without flushing already retained coverage; create a fresh GPU renderer for a clean baseline. Atlas rotation remains generation-checked and ordered by the existing draw path; this trial does not change it.

With **both** `gpu-profile` and `gpu-admission-trial`, `Gpu::path_cache_admission_set_trace(set)` reports per-set cumulative observations, repeats, collisions, evictions and current occupied slots. Observations count only eligible calls into the admission filter, not every path draw or complete-path cache hit. A collision is a distinct fingerprint encountered in a nonempty set; an eviction is replacement of an occupied slot. Counters saturate, reading does not flush or wait, and enabling/disabling resets them. Disabled admission and an out-of-range index return `None`. Profiling adds a fixed 256-entry diagnostics array and perturbs the admission path; it is not a timing configuration.

Deterministic controls check one-shot and cycling observations, bounded set collisions and zero fingerprint, forced hash collisions against exact retained identity, runtime opt-in, translation, rotation, and CPU/GPU pixels. The old FIFO continually evicted five repeating fingerprints in one set. The new [cycle controls](ENGINE-FIFTH.md) test convergence, not a fixed warm-up guarantee. No speedup is claimed. Qualify against baseline with separate processes, equal frame contents and completion boundaries, actual zero-hit streaming and stable/cycling counters, full pixel gates, raw balanced ABBA observations and tails on a quiet host. Include table memory, cache admission/eviction and atlas traffic; profile overhead is diagnostic, not final timing. Disable the feature or leave the runtime switch off to revert.

## Matched-vector distribution receipt

The ignored `vector_trial::profile_admission_sets` test is a **separate instrumented pass** compiled only by `gpu-vector-trials,gpu-profile`. Set `VECTOR_CASE` to one of the six matched cases, `VECTOR_TRIAL=admission` or `both`, and `VECTOR_FRAMES` to the desired supported length. Run that exact test with `--ignored --exact --nocapture` after building the locked profiled binary. It first checks the entire warmup and presented trajectory for exact baseline/trial pixel parity; it then creates a fresh renderer and records all 256 sets before and after the profiled window. `ADMISSION_SETS_BEGIN` records case, trial, frame count, warmup, completion boundary, path misses and summed observations; 256 ordered `ADMISSION_SET` rows include warmup counters and per-window deltas as well as both occupancy endpoints; `ADMISSION_SETS_END` closes the receipt. Adapter information is printed by the existing matched-vector helper. A caller must separately bind the executable, source revision, configuration and raw log; this text output is not authenticated.

The seam rejects saturated or decreasing counters, invalid occupancy, and any violation of the probation accounting identity: starting occupancy plus first observations equals ending occupancy plus evictions plus repeats. Multiple empty-to-occupied transitions are possible. Collisions require a nonempty set; evictions require a full one. It also checks total window observations do not exceed complete-path misses. Repeats and collisions concern fingerprints, not full path equality: a hash collision can count as a repeat. Cache hits, failed/oversized paths, and other paths that never reach `Kept::keep`'s admission filter are absent. Occupancy is an endpoint, not a high-water mark, and misses are a different counter. Empty and inactive sets are retained, so these rows describe the **observed filter input** and support per-set skew analysis rather than inferring a complete animation's identity distribution. The synthetic four/five-way unit controls are not measurements. Instrumented data must never be treated as the latency cohort.

### First required-Metal counter capture

On exact source `9d1aa514c451afc84151f2d3e577cd5230fa596b`, the locked profiled binary (`sha256:6b4dcf4f388115cca4cc313373097c77cb0c101628b907712941b156fb9bebfd`) ran the six fixtures separately on Apple M4 Pro / Metal with `VECTOR_TRIAL=admission`, 32 warmup frames and 64 recorded frames each. Exact baseline/trial pixel parity passed across all 96 frames per case; all 256 ordered set rows were recorded for each case.

| Fixture | Window observations | Repeats | Collisions | Evictions | Sets observing traffic |
|---|---:|---:|---:|---:|---:|
| Tiny stable | 0 | 0 | 0 | 0 | 0 |
| Tiny cycle | 1,544 | 504 | 1,040 | 1,040 | 252 |
| Tiny stream | 2,048 | 0 | 2,044 | 1,857 | 256 |
| Large stable | 0 | 0 | 0 | 0 | 0 |
| Large cycle | 128 | 128 | 0 | 0 | 97 |
| Large stream | 256 | 0 | 156 | 7 | 162 |

Tiny cycle and large cycle differ materially in this short profiled window: evictions occurred in tiny cycle, not large cycle. This does not establish a general admission policy, a speedup, or behavior on another backend. No latency samples were taken.

## Reusing the per-draw lookup key

The GPU path now binds the borrowed path and stroke to one precomputed cache key for the duration of a draw. For a bounded path whose successful draw reaches a cache insertion attempt within the entry-size budget, the lookup and insertion use one path-hash computation instead of two. Retained hits still hash once; oversized or clipped paths have their existing handling. Admission still observes the same key, and a retained hit still checks the complete path and stroke, including hash collisions. No cache policy, atlas order or coverage algorithm changes.

A standalone build of the actual cache and admission modules checked collision, short-path, hit and admission behavior with and without profiling; a test-only counter checks the number of key computations. These are structural checks, not a measured runtime improvement. The full GPU integration and pixel checks must run on the exact candidate before qualification. The existing `path_keep_ns` profiling interval no longer includes a second hash on these misses; it cannot be compared in isolation with older measurements as a complete path-cost change. Use matched end-to-end trials with pixel parity and a quiet host before making any speed claim.

The required combined-trial GPU lane includes `regression_streaming_path_keys_insert_and_retain_fresh_gpu_pixels`: changing fill and stroke paths each draw three times with admission disabled and enabled, and each frame is compared exactly against another GPU renderer whose coverage cache was cleared immediately beforehand. Trace assertions distinguish each expected miss and retained hit and reject clipped and CPU-fallback paths. This control is not a timing test; an actual successful exact-SHA required-GPU run is still needed for a parity verdict.

## Cycle cardinality and mixed-cohort reference receipt

The ignored `vector_trial::profile_admission_cycle_cohorts` test extends the 32-phase cycle reference to
two smaller cardinalities and one mixed stream/recurring cohort, all at the same bounded table and the
same draw budget. It is a **separate** required-GPU pass compiled by `gpu-profile,gpu-vector-trials`:

```sh
SUMIE_GPU_REQUIRED=1 cargo test --locked -p vello-oracle --features gpu-profile,gpu-vector-trials \
  --test dynamic_vector_bench profile_admission_cycle_cohorts -- --ignored --nocapture
```

Every cohort draws 32 fixture paths per frame for 32 measured frames (1,024 path draws), on a fresh
renderer, after `2 × period` warm frames so each recurring path is observed twice — the second
observation is what the filter admits. `cycle-N` means one recurring fingerprint set of `N × 32`
geometries; `mixed-4` means 16 of the 32 paths per frame recur every four frames (64 fingerprints) and
16 are one-shot (512 over the measured window). Nothing is timed: the receipt counts complete-path
hits and misses, atlas uploads, atlas rotations, uploaded atlas bytes, bytes sent, and the per-set
admission observations and events from the existing set trace. The cohort scenes are the reference
fixture's own geometry, one phase per path, and `regression_cycle_cohort_matches_the_reference_fixture`
holds the generator to `paths()` for the 32-phase lap and proves the one-shot half does not repeat
inside the drawn window.

The receipt asserts, per cohort: no clipped path (so the hit/miss identity is meaningful),
`hits + misses` equal to the fixed draw budget, hits equal to the recurring draws, misses
equal to the one-shot draws, one admission observation per miss and no repeat observation, and no atlas
upload in a fully settled cycle. It then draws the settled cohort's first measured scene again and
requires **identical presented pixels** from a second renderer on the same device whose coverage cache
is empty (32 misses, no clip) — a cache hit is never a pixel change. The full path and stroke of a hit
are still checked by the retained cache's own exact comparison; the unit controls
(`trial_hash_collision_is_only_an_admission_hint_never_a_false_hit`,
`regression_single_hash_admission_preserves_repeat_and_stroke_identity`) remain the identity evidence,
and this receipt adds the pixel half.

The stated table size is now checked instead of only written down:
`Gpu::path_cache_admission_table_bytes()` reports the filter's own
`SETS * WAYS * 8 + SETS * 3 = 15,104` logical bytes, and the adapter-free
`admission_receipt::tests::stated_table_bytes_match_the_admission_filter` compares it with
`STATED_TABLE_BYTES`. Changing the table shape now fails a test that runs without a GPU, next to the
paragraph above that states the number.

### First counter capture

Apple M4 Pro / Metal 4, debug profile, `SUMIE_GPU_REQUIRED=1`, one lap each, all 1,024-draw budgets,
`table_bytes=15104`, `sets=256`. Settled-cache parity passed for all four cohorts.

| Cohort | Recurring fingerprints | Hits | Misses | Atlas uploads | Observations | Collisions | Evictions |
|---|---:|---:|---:|---:|---:|---:|---:|
| cycle-2 | 64 | 1,024 | 0 | 0 | 0 | 0 | 0 |
| cycle-7 | 224 | 1,024 | 0 | 0 | 0 | 0 | 0 |
| cycle-32 | 1,024 | 1,024 | 0 | 0 | 0 | 0 | 0 |
| mixed-4 | 64 (+512 one-shot) | 512 | 512 | 32 | 512 | 376 | 0 |

The two smaller cardinalities behave exactly as the 32-phase reference once warm: a settled lap is all
complete-path hits, zero admission observations and zero atlas traffic. In the mixed cohort the
recurring half still settles (512 hits) while every one-shot path is observed once and missed; no
eviction occurred, so no set was full at an insertion. These are counter results on one backend, not
a speedup, not a latency sample, and not evidence for cycles larger than the table or for another
adapter. Cycle period is the only axis varied here: associativity (`WAYS`) cannot change without a
production change, so it stays open in the roadmap.

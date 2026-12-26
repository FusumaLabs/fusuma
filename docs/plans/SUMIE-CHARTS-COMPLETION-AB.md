# Charts queue completion policy A/B

`matched_gallery::charts_completion_policy_ab` is an opt-in diagnostic for the
remaining Charts host completion tail. For each of the two light Charts cases,
it uses the same target, scenes, dimensions, invalidation, draw submission,
and optional separate external copy for both engines and both policies. Each
sample must observe a queue-completion callback. The `wait` policy drives the
callback with `Device::poll(wait_indefinitely)`; `poll_yield` drives it with
`Poll` and host-thread yields. Each policy registers the same callback after
submission. Both report callback registration as part of the wait interval;
the elapsed `submit` boundary is unchanged from the ordinary gallery timing.
Policy order is balanced in groups of four and warmups precede observations.
Pixel gates run before and after the paired measurements. The original gallery
measurement is unchanged and does not register callbacks.

After an exclusive build and with all other build/GPU activity stopped, run
on the exact candidate SHA:

```sh
PERF02_COMPLETION_FRAMES=1000 PERF02_CASE=0/false/Charts \
  cargo test --release --offline --locked -p vello-oracle --features gpu \
  --test gpu_pages matched_gallery::charts_completion_policy_ab -- --ignored --exact --nocapture
# Repeat with PERF02_CASE=1/false/Charts.
```

Compare paired distributions of completed frames within each engine and
native/copy mode, not the two policies' submit times alone. Raw records include
sample, cycle, policy position and poll counts. This experiment adds callback
registration and changes host scheduling, so its values must not be pooled
with uninstrumented measurements. `poll_yield` may use more CPU. A difference
is evidence about the combined callback/poll/yield policy, not proof of GPU,
driver, thread-scheduler or shader causation, and no policy is proposed as the
production default on this evidence. A lack of difference does not exclude
other host scheduling effects. This test is neither integrated presentation
nor physical-display timing.

## Local diagnostic observation (2026-12-26)

Apple M4 Pro, AC power, Metal; source based on `6cec0de8` plus this change.
Exclusive release build with `gpu`, followed by 4-frame smoke and 1,000
samples per engine/mode/policy for each light Charts case. Both pixel gates
passed in each run. Logs: `/tmp/sumie/charts-completion-ab/{smoke-0,smoke-1,charts-0,charts-1}.log`.
The instrumented experiment submits two consecutive frames per engine/mode
per cycle and differs from the original sweep, so these distributions are not
comparable to its absolute latency figures. There was no independent repeat.

Total completed-frame time (milliseconds), **wait → poll/yield**:

| Design / engine / mode | p50 | p95 | p99 |
| --- | ---: | ---: | ---: |
| Cyberdeck / Sumie / native | 1.469 → 1.587 | 3.657 → 3.613 | 3.802 → 3.966 |
| Cyberdeck / Sumie / copy | 1.456 → 1.589 | 3.652 → 3.665 | 3.948 → 3.955 |
| Cyberdeck / Vello / native | 1.022 → 1.033 | 3.185 → 3.001 | 3.391 → 3.400 |
| Cyberdeck / Vello / copy | 1.048 → 1.092 | 3.313 → 3.293 | 3.453 → 3.424 |
| Fusuma / Sumie / native | 1.549 → 1.521 | 3.735 → 3.724 | 3.866 → 3.987 |
| Fusuma / Sumie / copy | 1.633 → 1.655 | 3.759 → 3.775 | 4.041 → 4.101 |
| Fusuma / Vello / native | 1.069 → 1.069 | 3.177 → 2.903 | 3.500 → 3.476 |
| Fusuma / Vello / copy | 1.114 → 1.115 | 3.181 → 3.053 | 3.473 → 3.444 |

For paired per-cycle total time, poll/yield beat wait in 551/465 of 1,000
Cyberdeck Sumie native/copy pairs and 552/501 of Fusuma pairs. Median
poll/yield calls per Sumie frame ranged from 7,625.5 to 8,029; these counts
are not CPU-time measurements. This single run does not support substituting
poll/yield as a tail fix: Sumie's p95 changes are small relative to the
observed tails and p99 did not improve here. Absolute times and elevated tails
are scoped to this perturbed diagnostic, not a causal explanation for the
unmarked run. Exact-candidate hosted qualification and the full-gallery pixel
gate remain separate.

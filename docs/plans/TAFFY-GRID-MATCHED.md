# Matched four-column grid: initial local observation

This measures the `lay04-grid-v1` fixture added in `walks_agree.rs` at
`a8cede15fefb4eb79ffb606138b93cc41a9a4ccd`. The test alternates the same
four-column, 12-leaf grid width between 120 and 160 px and checks every
rectangle against Taffy and freshly rebuilt trees before and after each batch.
Setup, first layout and retained edits are recorded separately. It does not
establish general CSS compatibility or a general performance ranking.

On an Apple M4 Pro, AC power and 80% battery before and after, macOS reported
no recorded thermal or performance warning. Rust release, locked offline,
`box-model,alloc`; allocation-counter instrumentation remained enabled. Two
short consecutive runs each had seven samples of 200 retained edits per engine.
Within each sample engine order alternated forward/reverse (four forward, three
reverse). Median nanoseconds per edit:

| Run | Toolkit | Standalone Tsubo | Taffy |
| --- | ---: | ---: | ---: |
| 1 | 1,157 | 975 | 7,728 |
| 2 | 843 | 714 | 6,036 |

Every named geometry and timing test executed once and passed. Raw JSON,
setup/first-layout samples, logs and before/after system state were written to
`/tmp/sumie/taffy-grid-timing-a8cede15/`. The large run-to-run shift and short
sampling window make this an exploratory observation, not a tail-latency result
or a cross-device claim. The allocation-instrumented paths and retained update
work are those of this fixture, not evidence about all rendering or layout
workloads. Re-run matched and longer before making optimization decisions.

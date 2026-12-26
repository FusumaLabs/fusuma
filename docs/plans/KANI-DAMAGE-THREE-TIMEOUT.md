# Three-rectangle damage proof: solver timeout investigation

The existing `pieces::kani_damage::damage_three_rectangles_coverage_and_bounds`
remains unchanged. The 600-second limit in hosted run
[51964573755](https://github.com/FusumaLabs/fusuma/actions/runs/51964573755)
at commit `83829f8cbcce7e13efc71bdfaa33c997e30ec1c3` ended without a verifier
verdict for this harness. This is neither a proof nor a reported counterexample.
The separately run fifth-rectangle harness succeeded on that run; it does not
establish the three-input property.

## Observed cost and possible sources

The driver in `scripts/ci/kani_tsubo.nu` runs each selected harness independently
with `timeout 600s`, recording both the exit code and the verdict. The captured
hosted log shows Kani 0.69.0 and CBMC 6.11.0. For the three-input harness,
symbolic execution completed in 41.98 s and produced 611,083 expression steps;
19,039 of 94,514 verification conditions remained after simplification. The
first displayed propositional instance had 5,859,525 variables and 27,795,189
clauses. Multiple CaDiCaL calls occurred, the first taking 150.8 s and the
second 68.2 s, before the log ends at another reduction and the next harness
starts. Intermediate `SATISFIABLE` lines are solver results, not a final Kani
verdict or a displayed counterexample. These observations locate the cost in
the generated symbolic/solver workload; they do not isolate one operation as
its proven cause.

Potential contributors to investigate include the three calls to production
`Pieces::add`, the restartable merge loop, and 128-bit area and waste arithmetic.
The production `covers` and `bounds` scans add further symbolic work. It would
be incorrect to replace or stub those operations with an unproved model, or to
infer that a lower unwind bound covers the same paths without unwinding checks.
The hosted trace contains loop-unwinding messages, but symbolic execution did
complete; the timeout was not simply an uncompleted unwinding pass.

## Optional exact-domain partition pilot (verifier verdict pending)

The opt-in `damage_pilot` job in the existing `Kani bounded verification` workflow runs four independent
harnesses on a checked clean exact SHA using Kani 0.69.0. They call a common
body containing the **unchanged**
construction, production calls and assertions. Partition only `x[0]` into the
closed intervals `0..=3`, `4..=7`, `8..=11`, `12..=15`. Keep every other
coordinate `0..=15`, all six dimensions `1..=4`, and the unwind bound and
unwinding assertions unchanged. The intervals are nonempty, disjoint, and
cover the original `x[0]` domain exactly; their union therefore covers every
original tuple, without translation or symmetry assumptions. No partition may
be skipped, allowed to time out, or reported as the original proof on its own.
This split may not reduce solver cost enough; it is an experiment, not a fix.

The pilot driver registers all four exact harness names separately. A lightweight
script test checks their concrete domain coverage, each source registration,
and byte-equality of the proof body with the original after removing only the
partition assumption. The ordinary driver still selects the original harness;
this pilot does not alter or satisfy that gate. Before claiming a proof, also
run a deliberately false assertion in each partition in a disposable experiment
to check verifier nonvacuity, and restore it before final verification. Report
per-partition runtime, exit status, complete Kani verdict, and any unwinding or
unsupported-operation failures. Compare the same input domain and every original
postcondition, including the length check after **each** insertion, `covers`
for each input and all four bounds inequalities. The proof still excludes empty
rectangles and saturating extremes and says nothing about viewport clipping.

For a focused reproduction of the existing timeout on an authorized Linux
runner with the pinned prerequisites, set `CARGO_NET_OFFLINE=true` and run
`timeout 600s cargo kani -p fusuma-ui --harness damage_three_rectangles_coverage_and_bounds --no-default-features`,
saving stdout, stderr, exit status, exact source SHA and tool versions. The separate, explicitly dispatched pilot records a 600-second limit, exit
status, elapsed time and Kani logs for each partition, and fails unless all
four return success. On the pinned hosted runner after checking out the exact
candidate, it can also be run directly:

```sh
nu scripts/ci/kani_damage_partitions.nu <exact-full-commit-sha> <new-absolute-output-directory>
```

GitHub dispatch uses the already registered workflow rather than a new workflow
file that GitHub cannot dispatch until it exists on the default branch. The
ordinary engine job still runs, including the original damage proof; the pilot
is a separate additive job with its own exact-SHA output and artifact. The
candidate ref must contain this input and pilot job. Once the workflow version
supporting the input is recognized by GitHub, dispatch it as follows:

```sh
gh workflow run kani-tsubo.yml -R FusumaLabs/fusuma --ref <candidate-ref> -f expected_sha=<exact-full-commit-sha> -f damage_pilot=true
```

The pilot does not run on the schedule or by default. Hosted dispatch behavior
and all pilot verifier verdicts remain unverified until the parent runs them.

The complete original project driver verifies exact clean source and writes a
receipt for every baseline harness:

```sh
nu scripts/ci/kani_tsubo.nu <exact-full-commit-sha> <new-absolute-output-directory>
```

A targeted success is insufficient to replace the full exact-SHA lane. If the
partitions time out too, retain the original proof as open and investigate a
separately verified decomposition; do not silently relax the contract, disable
unwinding checks, or extend the timeout as a substitute for a verdict. Kani was
not installed on the local host for this investigation; no proof experiment was
run locally.

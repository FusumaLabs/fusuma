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

## Exact-domain partition pilot (unsuccessful)

Hosted run [51979714702](https://github.com/FusumaLabs/fusuma/actions/runs/51979714702)
tried four nonoverlapping `x[0]` intervals, covering the original domain.
Each partition ran for about the 600-second limit without a successful verifier
verdict. This is neither a proof nor a counterexample. The ordinary three-input
harness timed out too. The full logs and prior pilot are preserved at
`f65f3441298cd860ee7bf5443f0e60963414311e`; this candidate does not re-run the
same split.

## Real-waste / nondeterministic decision pilot (not yet verified)

Hosted `51979714702` exhausted the 600-second limit on all four coordinate
partitions; splitting only the first x coordinate did not solve this workload.
An additive pilot now explores a different decomposition. The baseline harness
and the ordinary Kani gate remain unchanged. The pilot has two required proofs:

1. `damage_bounded_real_waste` calls the **actual** `waste` on every pair of
   nonempty rectangles with origins in 0..=15 and right/bottom at most 19. It
   checks `waste <= 361`, summed area <= 722, and the multiplication by four.
   These include all intermediate unions of the original inputs.
2. `damage_three_nondeterministic_waste` has a byte-identical original body,
   including every length, coverage and bounds assertion. Its Kani-only stub
   checks (not assumes) those pair preconditions at each production `waste`
   call and returns nondeterministically either 0 or 2^32. The former makes
   the comparison true, the latter false since the sum of areas is <= 722.
   Thus it overapproximates both outcomes of each real bounded comparison;
   production touch short-circuit and all actual geometry operations are kept.
   No assumption restricts the choice or original input domain. Both harnesses
   retain unwind checks at 6.

Neither a script guard nor a successful one of the two harnesses establishes the
baseline property. Inspect every actual verifier result, including stub matching,
assertions and unwinding. Confirm nonvacuity by running disposable variants
with an unconditional false assertion in each harness, without weakening input
constraints or leaving those changes in the candidate. A proof claim also needs
independent review of the overapproximation argument and all gates. No local
Kani verdict exists; this pilot may still time out or expose unsupported stubs.
Run opt-in through the registered workflow with `damage_pilot=true`; artifact
`kani-damage-model-*` retains both logs and statuses. The ordinary job remains
unconditional and its timeout is not hidden.

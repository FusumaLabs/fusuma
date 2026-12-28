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

## Real-waste and postcondition-partition pilot (not yet verified)

Hosted run [52350599018](https://github.com/FusumaLabs/fusuma/actions/runs/52350599018)
on `ad139658082138e6bdfe8b4e7d693cb28032250e` verified the real-waste
bound in 0.79 s. Kani recognized `super::waste -> pilot_waste`, but the
nondeterministic three-rectangle harness exhausted 600 s without a verdict.
The ordinary three-rectangle harness also timed out; neither timeout is a
counterexample. The four short-output/scratch/extent partitions and two other
batch proofs passed in the ordinary job. The original, unchanged damage
harness remains a required ordinary gate.

An attempted postcondition-slice run on `bfc150fd` did **not** establish
whether any target proof can complete. Kani `--harness` uses substring
selection: each target model name also selected its `_reachable` control, and
the latter was the only harness reached before each 600-second timeout. The
real-waste model did report success, but its command selected the failing
expected-failure control as well and therefore correctly exited 1. Its exit
status must not be reclassified as a successful standalone proof. The two
stub-outcome controls did return their expected failures. The receipts are
`/tmp/sumie/kani-bfc-model/`; none of the timeouts is a counterexample.

The next additive experiment retains the original nondeterministic harness for
comparison but slices its final loop by rect index:

1. `damage_bounded_real_waste` calls the production `waste` on every pair of
   nonempty rectangles with origins in 0..=15 and right/bottom at most 19,
   checking `waste <= 361`, summed area <= 722, and multiplication by four.
2. `damage_pilot_target_zero`, `_one`, and `_two` use the same arbitrary inputs,
   three production adds, intermediate length checks, and bound existence as
   the original. Each checks all three original final-loop assertions for one
   fixed input rectangle. All three are required; their union covers all
   original input choices and all three observed rectangle indices.
3. The Kani-only `pilot_waste` checks (does not assume) its input bounds on
   each intercepted call and nondeterministically returns 0 or 2^32. With the
   real area bound these respectively represent either outcome of the merge
   comparison. Touch short-circuit and production geometry operations remain.
   Each stub call checks the same two argument invariants without a loop, so
   the verifier need not repeatedly unwind the two-element check loop; this
   is an unmeasured solver-cost change, not a result. Every proof retains
   unwind checks at 6.

Hosted run [52395920704](https://github.com/FusumaLabs/fusuma/actions/runs/52395920704)
on `bee15bc189cad8e2bb3c37c4d490d7e473e82418` selected each renamed harness
individually. The production real-waste bound returned exit 0 with a success
verdict; its reachability control and both stub-choice controls returned their
expected named failures. All three target proofs timed out at 600 s; their
corresponding reachability controls timed out at 120 s. Each target proof's
symbolic execution took about 451–461 s, with 1,463,963 expression steps and
17,921 VCCs after simplification, then entered propositional solving. The
observed SAT results were intermediate solver calls, not Kani counterexamples.
The ordinary, unmodified three-rectangle gate also timed out. Artifacts are
`/tmp/sumie/kani-bee-model/` locally and the hosted run's artifacts.

The next pilot unrolls the three additions without changing their order or the
original per-add maximum-length assertions. After each addition it asserts a
more precise bound of 1, 2 or 3 pieces respectively, then assumes that **same**
condition for subsequent symbolic execution. The assertion precedes the
assumption and is a required Kani obligation on every path reaching that cut;
any input violating a proposed bound must fail that assertion, not silently
pass by pruning. No original input constraint or postcondition is narrowed.
This experimental cut aims to eliminate unreachable capacity-branch work; no
solver-cost improvement or proof is claimed before verifier and nonvacuity
receipts. Independent review must verify this assert-before-assume argument.
The original harness and ordinary gate do not use these cuts.

The renamed expected-failure harnesses do not contain any model harness name.
The script tests compare every registered proof name against each requested
substring, and the opt-in driver requires exactly one `Checking harness`
line naming the requested proof before accepting either success or an expected
failure. The driver also requires each verifier success and an explicit stub-match
message. Six separately run expected-failure controls check the shared real
bound helper, each target helper, and both stub outcomes. They must fail at the
single named assertion; compilation errors, timeouts, an unrelated property,
missing stub matching, or multiple failures are not nonvacuity witnesses.
The driver keeps source, tool version, per-harness logs and verdicts in the
`kani-damage-model-*` artifact. The controls use a 120-second limit; a timeout
is a failed experiment, not evidence of vacuity. No Kani run exists for this
new split. Even if all pilot proofs and controls pass, independent review of
the decomposition is required and the ordinary gate remains unconditional;
this pilot is not release qualification. Dispatch `kani-tsubo.yml` with the
exact full `expected_sha` and `damage_pilot=true`.

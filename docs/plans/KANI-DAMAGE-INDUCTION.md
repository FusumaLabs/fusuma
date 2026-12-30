# Experimental damage induction pilot

The transition obligation completed in 578 seconds in hosted run `52544522684`, but hit exit 124 at 600 seconds without a verdict in `52793882433` (`fd9ba312`). The latter run's base obligation and three reachability controls passed. Only the transition budget is raised; harness domains, assertions, unwind bounds and verdict requirements are unchanged. Another timeout is still a failure to obtain a verdict, not a counterexample or a proof.

The production `damage_three_rectangles_coverage_and_bounds` remains mandatory and unchanged. In hosted run `52402665640` at `0b8c80e9`, it had no verdict before the 600-second limit. The bounded-real-waste check passed; the abstract-waste target pilots also timed out. A timeout is neither a proof nor a counterexample.

## Proposed decomposition

The new pilot invokes the real `Pieces::add`, without stubs, assumptions about merge decisions, or suppressed unwinding checks. Both obligations use fresh rectangles with exactly the original domain: each coordinate `0..=15`, each size `1..=4`. The base starts empty and checks the new rectangle is covered, bounds enclose it, output pieces remain nonempty within `[0,19]` on each axis, and length is at most one. The transition starts with one or two independently symbolic active pieces, each nonempty, origin `0..=15`, and right/bottom at most 19. These states include many not reachable from an actual three-input run. It assumes an independently symbolic original-domain witness is covered by the starting state; it adds an independently symbolic fresh rectangle, and checks both witness and fresh rectangle remain covered and inside the reported bounds, all active output pieces stay bounded, and length is at most its starting length plus one and `MAX_PIECES`. Neither ordering nor non-overlap is assumed.

If both obligations verify and their assumptions are inhabited, the intended composition is: apply base to the first original rectangle. Apply transition to the second, with that first rectangle as witness. Apply transition to the third once for each of the first two rectangles as witness; each application starts from the same real two-add state and does not change it independently in the actual program. Universal quantification covers all allowed input triples and both witnesses. The base/transition assertions establish the bounded-piece and count premises for the next step, `covers` for every original input, the original per-add capacity bound, and final bounds for every input. An inactive slot is not constrained by the model: before full capacity, production reads only active slots and overwrites the slot it appends. This argument and the premise that all nonempty unions preserve the stated bounds need independent review; until reviewed and verified, this is a solver-cost experiment, not an alternative proof claim.

The pilot retains unwind 6 and all Kani unwinding checks. Expected-failure harnesses execute the base, the one-piece transition, and the two-piece transition before failing at separately named assertions. The driver accepts only the one named failure (not timeout, a compilation failure, a different failed check, or an accidental extra harness). These demonstrate at least one reachable execution for each case; they do not prove every domain value is reachable.

## Hosted receipt

The opt-in `damage_induction=true` job is separate from the unconditional ordinary job. It checks the full expected SHA, tracked cleanliness and Kani 0.69.0, and records each harness and each reachability control. The base obligation has 600 seconds, the transition obligation 900 seconds, and each reachability control 120 seconds. It does not imply the regular job has passed. On a parent-pushed candidate ref:

```text
gh workflow run kani-tsubo.yml -R FusumaLabs/fusuma --ref <ref> -f expected_sha=<full-sha> -f damage_induction=true
```

Inspect both job statuses, the per-harness verifier output and named failure checks. The new pilot has not yet been compiled or run with Kani, and may itself fail, time out, or expose a defect in the proposed invariant. Gitea execution is unavailable; this opt-in route is GitHub-only, while the existing Gitea availability notice remains unchanged.

# Wide-root trial: compact Thumb stack control

This is a static compiler control, not a timing, whole-program worst-case stack,
or hardware result. The wide-root implementation remains a local trial; this
control does not qualify its nested/multi-template behavior, toolkit parity,
browser behavior, compact runtime performance, or embedded stack budget.

## Matched comparison

A single no-std `Nodes<Id = usize>` fixture in
`scripts/layout-stack/compact_fixture.rs` calls the ordinary `tree::layout`;
it does not call the wide API. Its source SHA-256 was
`853dbff58922f3cc503c1f7ff761c829c5e7b577ecdae1262ac1282cce1b1e03`.
The same fixture, rustc 1.100.0 (LLVM 23.1.5), thumbv6m-none-eabi,
`-C opt-level=3 -C codegen-units=1`, and library/fixture compilation commands
were used for each source. The raw emitted assembly is retained at
`/tmp/sumie/wide-stack-comparison/{baseline,control,final}/fixture.s`.

| Source | fixture entry `.pad` | `place_walk_resolved` `.pad` | `place_children_resolved` `.pad` |
|---|---:|---:|---:|
| `5f66d1249f305effa35a7deba12a405028f4365b` main | 100 B | 20 B | 3332 B |
| `f5ccb846f58fa49ce5c9dc0489f06c478a9a8e17` wide trial | 116 B | 68 B | 3380 B |
| private cursor-monomorphization seam in this change | 116 B | 68 B | 3332 B |

Each named Thumb function also saves `{r4, r5, r6, r7, lr}` (20 B); the table
records `.pad` only. In this build the entry calls the walk, which calls the
children function; wrapped placement is inlined into the latter. The seam
removes the 48-byte increase from that emitted frame, but the 16-byte entry and
48-byte walk increases remain. Other frames and call paths were not exhaustively
accounted for. `.pad` values are compiler/fixture dependent, not a universal
stack guarantee. The caller-owned wide storage is not included in these frames.

Assembly SHA-256: baseline
`5df8adbfb4aa38b4fcff6ebd1583c2a78da3df627644035b7809ad992fa51f62`, wide
`1b553f6b0f92e4c98874f984e76b46d4e74e466fe31fbc393766c032a609a293`, seam
`1a9661efd2724509fbcefbd718b1f8fa134022029860bf64c81b40bc5a9b9475`.
A const-parameter-only dispatch trial was discarded because these frame sizes
were unchanged. Separating the cursor implementations removed the variant's
placement-frame increase without changing the existing cursor or node layouts.

To reproduce, use the same Rust toolchain, target, fixture, and source for each
comparison; `SRC` is the candidate worktree and `OUT` is a fresh external
directory. Run these commands from the worktree containing the fixture:

```text
rustc --edition 2024 --crate-name tsubo --crate-type rlib -C opt-level=3 -C codegen-units=1 --target thumbv6m-none-eabi $SRC/crates/tsubo/src/lib.rs -o $OUT/libtsubo.rlib
rustc --edition 2024 --crate-name fixture --crate-type lib -C opt-level=3 -C codegen-units=1 --target thumbv6m-none-eabi --extern tsubo=$OUT/libtsubo.rlib --emit asm scripts/layout-stack/compact_fixture.rs -o $OUT/fixture.s
```

Inspect `.pad` and `.save` in each named function's emitted prologue and the
`bl` call chain. Do not equate their local totals with a measured peak.

## Geometry checks and limits

Standalone `rustc --test` with warnings denied passed 240/240 on Rust 1.100 and
1.90; standalone strict Clippy and rustdoc passed. Both compact and wide
look-ahead tests check the correct ended child and a missing child. An initial
mutant reversing the child identity check survived the pre-existing 239 tests;
after adding those controls the same compiled mutant failed both named tests.
This tests the extracted seam, not a proof of all placements. On exact code
commit `7e6948bc59c41106eff843d1d1c2baf9283f77dd`, locked offline Cargo ran
`test -p tsubo --lib tree::extended_tree_tests` (26/26), `check -p tsubo --lib
--target thumbv6m-none-eabi`, and `clippy -p tsubo --all-targets -- -D warnings`
successfully. Logs and source/binary hashes are under
`/tmp/sumie/wide-stack-comparison/`. No hosted CI, Node-size test, browser oracle,
cross-walk parity, Kani, timing, or real-device check was run for this seam.
Keep the wide trial unmerged until its remaining compact-stack, runtime and
correctness gates are addressed.

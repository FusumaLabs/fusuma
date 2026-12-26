# Indexed extended grids: subtree membership regression

The unit regression `indexed_reused_slots_reject_template_from_a_previous_larger_subtree`
first lays out a nested grid with templates for both a root and its child. It
then reuses the same caller-owned index for a layout rooted at that child. The
old root remains a valid ID in the host tree but is outside the requested
subtree; it must be rejected before geometry, dirty marks, output or scratch are
changed. The index itself is scratch and may change on error.

On baseline `32a3d9f8` plus this regression, standalone `rustc --test` with
`-D warnings` passes. A deliberate local mutation of production
`layout_extended_many_indexed` changed the indexed membership traversal's
starting node from `Some(root)` to `Some(tree.parent(root).unwrap_or(root))`.
The mutant compiled; the 178 other default-feature standalone unit tests
passed, but the new regression failed because it received `Ok(())` rather than
`InvalidTemplate`. The original production source was restored. The check is
specific to this mutant and does not establish a mutation score or a complete
indexed-grid campaign. This manual mutation is not a cargo-mutants shard or a
hosted result. The ordinary deterministic mutation profiles remain unchanged.

A second manual mutant retaining `index[i].seen` instead of initializing it to
`false` also compiled and was rejected by the new test. It is not a newly
uncovered mutant: an existing unit test already rejects it through an
out-of-bounds panic for its nonexistent node ID. The new fixture uses a real
node outside the requested subtree and observes the erroneous successful return.

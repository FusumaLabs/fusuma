# Clipped shifted-shadow control

`regression_clipped_shifted_shadow_matches_padded_cpu_and_integer_oracle`
compares Sumie's GPU filter-layer path with two references. Four opaque,
axis-aligned rectangles use zero-blur drop shadows in all four offset
quadrants; their layer and rectangular output-clip origins are nonzero. An
unclipped CPU scene is drawn on a surface padded by 24 pixels and cropped
only after the effect. A separate integer rectangle oracle checks painter
order, output clipping and translation at every pixel. Each case must contain
visible shadow whose source is outside the output clip, visible foreground,
and clipped foreground. All colors and coverage are opaque whole levels, so
the test requires exact pixels even on non-exact-blend devices; it does not
change the existing tolerance for translucent or antialiased scenes.

The required GPU trial gate checks the test's exact successful name once,
with `SUMIE_GPU_REQUIRED=1`. This rejects skipped adapters and zero-test runs.
`clipped_shadow_cpu` separately compares the padded CPU render, an actual
clipped CPU render, and the integer oracle. The Rust 1.90 standalone check
rebuilt the exact checkout's Tsubo, fusuma-render and Sumie sources and the
locked cached embedded-graphics dependency sources; it passed three named
tests. A freshly rebuilt Rust 1.100 direct build passed the same three tests
with strict Clippy. Compiled controls removing the clip, zeroing the offset,
and reversing the oracle's offset were caught. This direct build is not Cargo
feature-matrix qualification. The new GPU test was not compiled or run in
that local check: hosted required-GPU execution is still required. There is
no Vello comparison, timing or general effect-layer correctness claim here.
The fixture does not test blur, translucent inks, rounded clips, off-surface
foreground, transforms, chained filters, or RGB565.

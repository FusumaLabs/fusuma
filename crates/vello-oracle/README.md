# vello-oracle

Vello on the CPU behind Fusuma's `Renderer`: the reference sumie is held to. Never published, and no Fusuma crate
depends on it outside tests; sumie replaced it as Fusuma's renderer. Vello's code stays a source of ideas (its sparse
strips, its blurred rounded box, its image sampler, its filters) and of numbers to compare with.

- `crates/sumie/tests/against_vello.rs`: shapes, strokes, shadows, clips, gradients, images, filters, compose modes.
- `crates/sumie/tests/text_oracle.rs`: text laid out by Parley and drawn by both.
- `tests/gallery_pages.rs` (ignored, run by hand): every gallery page in both designs and themes, pictures and times.

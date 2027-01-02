# vello-oracle

Vello on the CPU behind Fusuma's `Renderer`: the reference sumie is held to. Never published, and no Fusuma crate
depends on it outside tests; sumie replaced it as Fusuma's renderer. Vello's code stays a source of ideas (its sparse
strips, its blurred rounded box, its image sampler, its filters) and of numbers to compare with.

- `crates/sumie/tests/against_vello.rs`: shapes, strokes, shadows, clips, gradients, images, filters, compose modes.
- `crates/sumie/tests/text_oracle.rs`: text laid out by Parley and drawn by both.
- `tests/styled_typography.rs`: explicit em and tracking reach the oracle's measurement, drawing and editing.
- `tests/typography_agreement.rs`: the same `TextStyle` request — line height, explicit em, fractional tracking,
  face and alignment — gets the same measured box, caret, hit test and selection spans as the CPU engine, on every
  vector face; an icon style keeps its icon font and its line-height square grid rather than falling back to the
  bitmap one, and a style this backend cannot shape edits at the width it paints.
- `tests/gallery_pages.rs` (ignored, run by hand): every gallery page in both designs and themes, pictures and times.

- `tests/gpu_pages.rs` (feature `gpu`, ignored sweep): compares GPU pages with the original page-wide RGB mean bound,
  plus 32×32 tile-mean and >10-level pixel-count guardrails and exact opaque alpha. A separate GPU fixture checks
  transparent and half-alpha pixels. Local metrics also report RGB maximum and alpha mean/max/count. Run with
  `SUMIE_GPU_REQUIRED=1 cargo test --release -p vello-oracle --features gpu --test gpu_pages -- --include-ignored --nocapture --test-threads=1`
  on a GPU runner. Without that variable, a missing adapter prints `SKIPPED` under `--nocapture` and returns; the Rust
  harness reports that return as passed, not as a native ignored test. Device or initialization failures are errors.

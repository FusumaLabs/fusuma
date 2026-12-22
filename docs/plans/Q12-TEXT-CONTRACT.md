# Q12: strict shaping and portable text contract

**Status: proposed decision, not implemented or accepted.** Source inspection at
`8944939e126a49c4f3651b609c65c106577c8c11`; no build, rendering, hardware, or
runtime validation was performed for this document. Do not remove the existing
CPU methods on the strength of the common-style migration alone. Pre-1.0 API
compatibility is waived, but observable behavior still needs a deliberate
replacement and coordinated caller migration.

## Decision proposed

Use **one `TextStyle` request**, not a second metrics argument that can disagree
with it. Preserve two explicitly different contracts:

1. `Renderer` remains the default **portable, fallback-capable** interface for
   widgets. `size` is line height, `font_size: Some(em)` and `tracking_64` ask
   for explicit typography, and `font_size: None` retains legacy sizing and
   ignores tracking. It can select icon, atlas or bitmap paths; operations do not
   report whether fallback was used. Integer caret, hit-test and callback spans
   remain its contract. `measure_text_ink` has its own optional availability;
   unavailable ink is not empty ink.
2. Add a **separate opt-in strict-shaped capability** using the same `TextStyle`
   and fractional editing coordinates. Refusal is a result, never permission to
   silently call the fallback path. Default unsupported implementations allow
   backends to opt in individually; the CPU implementation is the initial
   target, not a promise that GPU or no-alloc backends already support it.
   Keeping this separate avoids imposing floating-point editing or allocation on
   embedded callers and leaves current `Renderer` behavior unchanged.

The following is a design sketch, not an available API or a commitment to these
names; exact trait placement and feature boundaries need implementation review:

```rust
// Illustrative signatures only. Extend Renderer; its associated Error is the
// target error. Supply default bodies returning None/Ok(None), without callbacks;
// no result type needs alloc. Backends opt in by implementing the trait.
trait StrictShapedText: Renderer {
    fn strict_measure(&self, text: &str, style: &TextStyle) -> Option<Size>;
    fn strict_draw(&mut self, text: &str, at: Point, style: &TextStyle)
        -> Result<Option<Size>, Self::Error>;
    fn strict_caret_x(&self, text: &str, style: &TextStyle, at: usize) -> Option<f32>;
    fn strict_index_at(&self, text: &str, style: &TextStyle, x: f32) -> Option<usize>;
    fn strict_selection_spans(&self, text: &str, style: &TextStyle,
        lo: usize, hi: usize, out: &mut dyn FnMut(f32, f32)) -> Option<()>;
}
```

`None` means unavailable, including for a strict request without explicit valid
metrics; `Some(())` with zero callbacks is distinct from unavailable. An
unsupported selection must make **no callbacks**. `strict_draw` returns
`Ok(None)` and changes no pixels if unsupported; `Err` is a target/blend error,
and, as today, earlier glyphs may already have painted. `Some(size)` reports
the layout actually used, including supported empty or transparent text and
clipped or safe-band-skipped drawing. The proposed strict operations do not
claim atomicity on target failure, or that supported text necessarily paints.

For the initial CPU implementation, reject disabled runtime text, zero em or
line height, `Bitmap`/`Icons`, missing requested vector families and current
non-translation affine state, just as the current methods do. Configured font
fallback *within vector shaping* remains allowed: strict refers to the shaping
path, not a promise that every glyph came from the first face. Integer
translation, clip and masks retain their existing handling. Style color and
alignment affect draw as today; geometry is relative to the laid-out left edge,
not the anchor. Preserve current byte-boundary, selection order and `f32`
hit-test edge behavior, including non-finite inputs, rather than inventing a new
clamp rule. The current API has no strict ink query: adding one, affine strict
support, or detailed refusal reasons requires a separate contract and tests.

No measurement/draw agreement is promised across a changed renderer state,
font configuration, request, text, or backend. In particular, capability can
change after measuring; every operation must check its own state. This avoids a
TOCTOU-prone boolean `supports_text()` that authorizes a later draw. A future
layout handle would need explicit lifetime, invalidation and cache semantics.

## Source comparison and migration map

| Current call site / API | Current observable behavior | Proposed migration |
| --- | --- | --- |
| UI (`fusuma-ui/src/textinput.rs` and normal widgets), `Renderer`/`Measure` | Styled measure, paint, caret, index and selection use integer portable operations; fallback is allowed. | Keep these calls and propagate the same themed `TextStyle`. No strict requirement for ordinary UI. |
| `sumie::Embedded::{measure_text_with_metrics,draw_text_with_metrics}` | CPU-only explicit metrics; supplied metrics override style size and typography; zero tracking. Refuse unsupported paths; drawing returns measured `Size` or target error. | Construct a copy with `size = metrics.line_height`, `font_size = Some(metrics.font_size)`, `tracking_64 = 0`, preserving font/color/alignment/knockout. Call strict measure/draw. Do not map `None` to fallback. |
| `Embedded::{measure_text_with_spacing,draw_text_with_spacing}` | Same refusal and paint behavior; spacing carries explicit em, line height and 1/64 nonnegative tracking and overrides style typography. | Copy those three values into `TextStyle`, preserve other fields, call strict measure/draw. Zero spacing must match the metrics path exactly. |
| `Embedded::{caret_x_with_spacing,index_at_with_spacing,selection_spans_with_spacing}` | `Option<f32>`, `Option<usize>` from `f32` x, and `Option<Vec<(f32,f32)>>`; multi-span bidi and refusal observable. | Use strict fractional functions; collect callbacks in the legacy order only where a caller needs a `Vec`. Never round before hit testing or combine spans. |
| `sumie/tests/typography_contract.rs`, `sumie/tests/gpu.rs`, CPU `mod.rs` tests | Strict methods are reference and refusal/fractional controls; the GPU test compares canonical geometry to rounded CPU strict geometry. | Migrate the oracle to the new strict API **only after** independent controls are retained. The successful common subset alone cannot justify removal. Keep backend-specific GPU acceptance separate. |
| `fusuma-text` `TextEngine` explicit methods and its README | Lower-level shaping API also has metrics/spacing methods; these are not calls to `Embedded` and expose layouts. | Out of scope for removing `Embedded` wrappers. Do not delete or silently change `TextEngine` APIs as a side effect. Review them separately. |
| External `Embedded` consumers | Unknown from this repository; callers may rely on refusal, float coordinates, or metrics taking precedence over style. | Document the explicit mapping and breaking change; leave old methods until replacement and all falsifiers below pass. |

The named CPU integration tests exercise normal styled versus strict RGB565
pixels and fallback refusal; `gpu.rs` compares CPU/GPU common paths including
clips and affine draw. Those are source locations, **not results for this
proposal**. In-tree grep found no production call of the `Embedded` strict
methods outside their own implementation; tests are real consumers and external
callers remain unknown. `fusuma-text` method names are similar but are a
different layer.

## Required compatibility falsifiers before removal

- Compare old and replacement for zero/nonzero tracking, differing `style.size`
  and typography fields, center/right alignment, color, and configured fallback
  runs. Require equal sizes, pixels and support results; explicitly test that old
  metrics override the style and the migration copy applies that precedence.
- For disabled text, zero em, zero line height, bitmap, icons, missing font and
  non-translation affine: every strict query refuses, selection calls nothing,
  strict draw returns `Ok(None)` and a pixel snapshot stays unchanged. Test
  translation separately as supported. Demonstrate that canonical fallback can
  still draw where strict refuses; do not broaden refusal in `Renderer`.
- Distinguish unsupported from supported empty/transparent/clipped/safe-band
  draws and from a target error; inject a blend error after an earlier glyph and
  verify the existing partial-paint contract. Verify clip, mask and translated
  aligned paint against the existing implementation.
- Compare fractional caret and all ordered bidi selection spans without rounding;
  exercise hit tests near fractional cluster boundaries, invalid byte positions,
  empty ranges, mixed scripts, ligatures, and non-finite `x`. Show that an
  integer `Renderer` substitution fails at least one genuinely fractional case.
- For common successful requests compare styled measure, placement and ink
  advance with strict measurement, plus canonical integer caret and span rounding
  against strict coordinates. Preserve `font_size: None` legacy behavior and
  unsupported-backend bitmap/icon fallback. Never assume unavailable ink is an
  empty rectangle.
- Check fixed/no-alloc and alloc feature sets, feature-off builds, shaped CPU
  output and GPU paths independently, with the existing pixel tolerances and
  no `Node` budget changes. A default-unavailable strict GPU implementation is
  not GPU parity evidence. Test the sketch's object safety and the actual
  blanket/default implementation against existing renderers before choosing trait
  placement; avoid adding a required method to every downstream implementation.

The parent owns the exact-head combined CI, native evidence, and release
acceptance. This proposal alone neither closes Q12 nor authorizes deleting APIs.

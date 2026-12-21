# Typography default migration

This change intentionally alters the normal runtime-vector text contract. `TextStyle::size`, `TextSizes` text roles,
and the ordinary `TextEngine` size parameter now mean **font em**, not a target line height. The authoritative default
requested line box is `fusuma_render::default_text_line_height(size)`: `size + ceil(size / 4)`, saturating on overflow.
For example, size 15 requests a 15px em and 19px line height; before this change the ordinary vector path used a
15px target line and a roughly 12.4px em. Size 20 now requests 20px em and a 25px line rather than a roughly 16.5px em.
Parley uses the font's metrics and quantized half-leading; mixed fallback faces can enlarge the actual line box.

This applies by default to ordinary runtime vector text through `TextEngine` and consumers of its normal layout,
including Sumie's runtime vector CPU path and its GPU forwarding, desktop canvas, and the Vello oracle. Measurement,
painting, caret, hit, selection and supported ink metrics use the same ordinary request. Larger glyphs and line boxes
change widths, wrapping, baselines, caret/selection geometry and pixels; textarea rows become taller. Text input caret
height now follows the renderer's measured line, clipped to the control height. Fixed-size fields, controls, clips and
golden images should be reviewed and updated, not automatically scaled by a compatibility shim.

Bitmap and build-time atlas paths remain discrete low-resource backends; their existing size selection and coverage are
not equivalent to the new runtime-vector em or line box. Icons retain their existing square semantics. A font or backend
change can therefore still change metrics. Explicit `TextMetrics` remains for choosing a **different** em/line-height
pair, and `TextSpacing` remains a distinct tracking choice; these are not an old-default switch. Revisit theme sizes,
custom `TextStyle` construction, layout assumptions and any tests that expected the old vector recipe. Consumers that
measure with an explicit request must paint and edit with the same request and font configuration.

This is a source change, not a release or acceptance claim. See the candidate's separate verification report for the
checks actually run. In particular, bitmap/atlas parity, native rendering, fixed-height clipping, and accessibility
geometry need their own checks before shipping.

The existing input-method composition path paints separately shaped text fragments and uses prefix measurement in
places; complex-script, ligature and bidirectional preedit placement can differ from a single combined shape. This
change does not resolve or validate that pre-existing behavior. Test IME/caret positioning separately on real hosts.

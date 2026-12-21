# Test fonts

`bitmap_sbix.ttf`, `bitmap_cbdt.ttf`, `blocks_sbix.ttf`, `blocks_cbdt.ttf`, `fallback_sbix.ttf`, `hybrid_sbix.ttf` and `hybrid_cbdt.ttf` are derived from `colr_1.ttf` under the same Apache-2.0 license (`colr_1_LICENSE`). `nu crates/sumie/tests/fonts/make_bitmap_fixtures.nu` regenerates them from the repository root using Nushell only. The source font is SHA-256 checked, and `--output <directory>` writes elsewhere without modifying these fixtures. The generated U+F0100 glyph has a 2×2 PNG strike with opaque red, half-transparent green, transparent and opaque blue samples. `blocks_sbix.ttf` and `blocks_cbdt.ttf` are separate 8×8 strikes whose four 4×4 colour regions permit strict opaque-colour checks after sampling; the original 2×2 fonts remain the exact-texel and interpolation fixtures. Bitmap fixtures omit COLR/CPAL; hybrids retain both tables to verify that COLR takes precedence. `fallback_sbix.ttf` contains a corrupt 16-ppem strike and a valid 32-ppem strike to exercise bounded selection recovery. These are deterministic parser/render regressions, not representative production emoji fonts.

`colr_1.ttf`: Google's "COLRv1 Static Test Glyphs" (from `googlefonts/color-fonts`, as shipped with `ttf-parser`'s
tests), Apache-2.0 (`colr_1_LICENSE`). Every paint of COLRv1 on a glyph of its own, mapped from U+F0100: gradients of
each kind and extend, transforms, clip boxes, the 28 composite modes, the foreground colour. Used by the colour glyph
tests of sumie and `fusuma-text`.

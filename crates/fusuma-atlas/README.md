# fusuma-atlas

The types of a glyph atlas: one face at one line height, rasterised at build time to 4-bit coverage, with its glyph
table and kerning. `fusuma-fonts` generates them for text, and a renderer without a vector rasteriser can draw from them. `no_std`, no allocator, no floating point; there are no cargo features.

```toml
fusuma-atlas = "0.3"
```

```rust
use fusuma_atlas::Atlas;

// No atlas was linked for this face.
assert!(Atlas::pick(&[], "inter", false, 15).is_none());
```

## Licence

MIT.

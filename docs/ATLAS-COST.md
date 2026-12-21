# Embedded font atlas generated-data cost

`scripts/atlas_cost.nu` is an **opt-in, read-only** comparator for an existing `fusuma-fonts` build output directory. It does not generate an atlas, invoke Cargo, choose a configuration or change defaults. The parser and scalar-field arithmetic are pinned to the generator and atlas types at `7af7fbf`; it fails closed if either source file changes. Deliberately review/update the parser and pins when those files change.

## What the numbers mean

The generator rasterizes each linked face at each configured line height. For each glyph it appends `ceil(width / 2) * height` bytes: two 4-bit coverages per byte, with each glyph row padded to a byte. Its `.bin` is the concatenation of those rows. The comparator parses each generated glyph record, checks ordered unique codepoints, contiguous offsets and row lengths, checks that the binary's actual byte length matches, and hashes the binary. Thus **coverage bytes are exact for the supplied generated files**, not a prediction from point size.

The Rust glyph metadata is not contained in that `.bin`. Each generated strike has one `AtlasGlyph` record per glyph, and the per-face `Kerning` array is shared *logically* across strikes in generated source. The tool reports those entry counts separately. It also reports `glyph_field_width_sum_bytes = entries × 14`, the sum of the declared widths of `u32`, `u16`, four one-byte fields and `u32`, without padding; a kerning pair's declared fields sum to 6 bytes. These are **field-width arithmetic**, not `size_of`, an object-file allocation, an actual serialized array, a linked flash measurement, or an additive flash-cost estimate. Rust layout, target alignment, pointers, compiler optimizations, deduplication, dead stripping, sections, fonts, other metadata and the linker all affect the final image. `Atlas` and `Kerning` descriptors, font data, code and other shared objects are not included. Do not equate any sum here with flashed device bytes.

Both selections are made from the **same already-generated output**. Each requested size must exist for every generated face; the codepoint sets and size matrix must be consistent. The B-minus-A coverage and glyph-entry deltas tell what the existing generated strike records contain, not what a new target binary will save. Removing a size can change `Atlas::pick`'s selected size, rendering and layout; test usability and fallback behavior independently. The tool does not verify bitmap contents against a rerasterized font, and ignores stale `.bin` files not referenced by `atlas.rs`.

## Use and provenance

```text
nu scripts/atlas_cost.nu <fusuma-fonts-OUT_DIR> <source-root> --a '10,15' --b '10,15,20'
```

Both arguments are explicit; no strike selection is a new default. The `OUT_DIR` must contain the generator's `atlas.rs` and referenced `.bin` files. The source root must contain `Cargo.lock`, `crates/fusuma-fonts/build.rs`, `crates/fusuma-atlas/src/lib.rs`, the font catalog and the referenced face `.ttf` files. JSON on stdout includes per-strike coverage sizes, glyph counts, field-width sums and file SHA-256 hashes, per-face kerning counts, selection totals, and B-minus-A deltas. It fingerprints and rechecks the generated output and source files during inspection. These hashes identify inspected files; they **do not prove** the build output was produced by those source inputs. Preserve the actual build command, source tree, feature set, `FUSUMA_SETTINGS`, lockfile, toolchain and generator log independently when that claim matters. A changed or unsupported generator fails rather than silently using stale assumptions.

For actual flash budget work, after separate build authorization, make matched target builds with explicit settings and features, capture complete maps and `size`/section reports, compare release artifacts and verify on the intended target. Attribute linker-retained coverage, glyph metadata and shared kerning carefully; record the target triple, compiler, linker, flags and alignment. The result is a linked-image comparison, not a device measurement until independently tested on hardware.

## Historical generated-output observation (not a 7af7fbf build attestation)

A read-only inspection was made of the pre-existing `/tmp/sumie/clip-rollover/release/build/fusuma-fonts/0c738d8aba096609/out` on the local machine. Its `atlas.rs` SHA-256 was `8ecdd923ebc25df4ec7fd4f91ffc28846652d8283213a61b950a1ebe3143b082`. The source inputs supplied to the tool were individually copied from `7af7fbf` and checked against their Git blobs, **but the historical output's original build/source/lockfile provenance has not been independently established**. In particular, recording the 7af7fbf source lockfile hash does not establish that the old output used that lockfile. Treat this as a reproducible observation of the hashed retained output only; do not cite it as an exact-commit build or device flash result. These are sizes of the binary coverage files, in bytes:

| Face | Line | Coverage bytes | Glyphs | Coverage-file SHA-256 |
|---|---:|---:|---:|---|
| Inter regular | 10 | 7,041 | 338 | `3105300b09e5fe390cc4b8aea4a4fb4e84a2a8939ab494fed41ac20542209539` |
| Inter regular | 15 | 13,572 | 338 | `710d894c965c3f1fea4057d8ac7764902c41c93d2d3fe6658000db9c16840f43` |
| Inter regular | 20 | 21,583 | 338 | `278fc81cc21a7be6ba56010b9ff13e836ae9b099bca5283b8e35ade999967ed0` |
| Inter bold | 10 | 7,247 | 338 | `4fb594782e52d139b8a9d47628c2efde5f8dc19209fcc9548725ca8a33ff6dd3` |
| Inter bold | 15 | 14,482 | 338 | `fd80e2e21e64d1013396c53173e3c60c40c5928666ef4d8b9b4519269190e7a7` |
| Inter bold | 20 | 23,510 | 338 | `782927bf8218f6bbc0e67846675bcfc8ef2e1a6cab10546a4dbef500fc0c701d` |
| JetBrains Mono regular | 10 | 7,088 | 338 | `f680cd0eaca5f387ea1b7cb173e77b4955316ac98ea13bee6144ca8c9026d24a` |
| JetBrains Mono regular | 15 | 11,498 | 338 | `b543f67d6d4526e3842a8331bc48eda4423d817c69eaaac7e89129b4efb83a21` |
| JetBrains Mono regular | 20 | 19,083 | 338 | `df7f61b9da1fd63ec2ac48e47a8caf7d19c94aab62647a31adbdd0fd650218e0` |

Across these three faces, line 10 contributes 21,376 coverage bytes, 15 contributes 39,552, and 20 contributes 64,176. Selecting 10+15 versus 10+15+20 compares 60,928 versus 125,104 coverage bytes, plus 2,028 versus 3,042 glyph records. Adding 20 adds 1,014 records; their declared scalar-field widths sum to 14,196 bytes, **not measured flash**. Generated logical kerning pairs are 1,048 for Inter regular, 1,240 for Inter bold and zero for JetBrains Mono; that is unchanged between these two selections. The 7af7fbf generator, atlas types and catalog SHA-256 values were respectively `db7c2e8005ab442946c79f8858b597423923387b49df23e85cf59f003eb5f09f`, `445e1a6ab2e71ad2d4471258f76b5d561d5515414a0529e8967411b1f888c0b2` and `3d16f4dc2e88e5cf887831db75d8e4fbcd82e8a8de1e53777cb47cad7abbfa38`. The inspected source copies' lockfile SHA-256 was `352329c8ec9fb16321b361037521fddca488900aaea209d79dc0c47d20344f40`; the Inter regular, Inter bold and JetBrains Mono regular TTF hashes were respectively `fe93d70ff38f903b0ab5eda322246907b1c25be91e08abc6f097fc5f3b91eab7`, `87f7084d221338a3f522bddf868518622a930a8c2795c9940c66bde87bee0b5b` and `936f4497816cd08f7b50320ddaa9a3b11d1858bce7b06363a5f3239d30b5bdce`. Again, those source hashes do not establish the old output's inputs. No build, rasterization, hardware run or linked-size inspection was performed for this observation.

## Tool checks

`nu scripts/tests/test_atlas_cost.nu` exercises synthetic valid and corrupted glyph, kerning and atlas records, selection errors and mismatched binary lengths. Those test fixtures are not measurements. Run the normal source and target checks independently before relying on or shipping the tool.

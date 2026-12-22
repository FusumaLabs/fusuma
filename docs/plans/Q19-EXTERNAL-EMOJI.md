# Q19: external emoji font tests (prepared, not executed)

These tests require operator-supplied fonts. They never download, copy, vendor, or upload font files. Their presence does **not** close Q19: no real font has yet been staged or rendered in this worktree. Pin checks authenticate the bytes against the specified Git blobs, not the supplier, local tool, machine, or execution provenance.

## Inputs and redistribution

| Variable | Pinned upstream font | Bytes | Git blob |
| --- | --- | ---: | --- |
| `Q19_CBDT_FONT` | [NotoColorEmoji-noflags.ttf](https://github.com/googlefonts/noto-emoji/blob/3f09871afd5de7289104b2feb6192f5c196af32a/2D/fonts/NotoColorEmoji-noflags.ttf), commit `3f09871afd5de7289104b2feb6192f5c196af32a` | 9,891,544 | `bdbebfd2dfd1c0218b7684c92d99b5d9ff78f96a` |
| `Q19_COLR_FONT` | [Noto-COLRv1-noflags.ttf](https://github.com/googlefonts/noto-emoji/blob/3f09871afd5de7289104b2feb6192f5c196af32a/2D/fonts/Noto-COLRv1-noflags.ttf), same commit | 3,038,756 | `a88cf77a3b73f883f5c9e860ddc9de5f5de32cf0` |
| `Q19_SBIX_FONT` | [noto_noflags-sbix.ttf](https://github.com/googlefonts/color-fonts/blob/e830e042b0e93fd5b0197a7fe9f0398f6d87f467/fonts/noto_noflags-sbix.ttf), commit `e830e042b0e93fd5b0197a7fe9f0398f6d87f467` | 9,017,164 | `2e661a477af4dee62bbeff3ca2e785d6e2a7c2d9` |

Use the Noto [font-specific OFL 1.1](https://github.com/googlefonts/noto-emoji/blob/3f09871afd5de7289104b2feb6192f5c196af32a/2D/fonts/LICENSE), not merely its repository-root license. The Google `color-fonts` [distributor license](https://github.com/googlefonts/color-fonts/blob/e830e042b0e93fd5b0197a7fe9f0398f6d87f467/LICENSE) and the [pinned artwork's Apache 2.0 notice](https://github.com/googlefonts/noto-emoji/blob/b960563a023fbd1337227bf2a8a2d5a91889a333/svg/LICENSE) must accompany applicable redistributions. Check embedded notices and reserved names; do not assume permission to redistribute Apple Color Emoji. The sbix font is a Google experimental build, not evidence of Apple-specific behavior.

Stage approved, unmodified fonts in an operator-controlled external directory, with licenses retained there. Independently record source, Git blob, SHA-256, byte count and selected face/table metadata, and keep the original logs and licenses with the receipt. The test hashes the actual loaded bytes via `git hash-object --stdin`, checks length, requires CBDT/CBLC or sbix or COLRv1/CPAL as appropriate, and refuses any missing or mismatched input. Git must be available. The file paths printed in logs can contain local private information; review logs before sharing. SHA-256 and full license verification are operator duties, not performed by this test.

## Execution, only in an authorized offline slot

Export all three environment variables to explicit staged file paths. Use a candidate-specific warm target, locked/offline dependencies, two jobs, an independent disk guard and the project's required free-space floor. Examples (the test names must report **one passed each**, not zero, filtered, or ignored):

```text
cargo test --locked --offline --jobs 2 -p sumie --features bitmap-color --test external_emoji
cargo test --locked --offline --jobs 2 -p sumie --features bitmap-color --test external_emoji external_emoji_cpu -- --ignored --exact --nocapture
SUMIE_GPU_REQUIRED=1 cargo test --locked --offline --jobs 2 -p sumie --features bitmap-color,gpu --test external_emoji external_emoji_gpu_required -- --ignored --exact --nocapture
```

The first command runs only synthetic guard controls. The other two tests are explicitly ignored by default, require **all three** assets, and fail if any is absent or mismatched. The GPU test always requires a device even without the environment variable; without `gpu` the identically named test fails rather than claiming success. Separately record actual adapter, backend, device identity and host with an approved adapter receipt: this test does not expose those. A software adapter is not a physical GPU result. `WGPU_BACKEND` selection is not itself proof of adapter choice. Save raw stdout/stderr and the exact binary/toolchain/commit provenance.

## Scope and gaps

The CPU probe checks actual shaped fallback face bytes/index and nonzero glyph IDs for 😀, 🎉, 🔥 at 32 and 64 line pixels, plus primary/fallback selection for `A😀B`. It requires chromatic pixel witnesses, compares full vs strip repaint exactly, and probes affine and RGB565 paths. The GPU check independently registers each font, requires chromatic output and compares CPU and GPU with the existing GPU-suite exact-device or mean <0.5 policy. These are structural, metamorphic and backend parity checks, **not an independent bitmap pixel oracle**; mean across a whole image can hide a localized error. The test does not identify a selected bitmap strike, compare decoded PNG/bearings against an independent decoder, prove exact strike sizes, capture GPU affine or strip repaint, or prove that the two renderer instances chose identical face runs. Printed shape diagnostics come from a separately created text engine, not the renderer's private engine.

For full Q19 closure, independently inspect each selected glyph/strike/PNG/bearings and compare premultiplied samples, test exact and resampled strike sizes, clips and affine/full-strip GPU, and run independent COLRv1 reference comparison on the same bytes with the existing <1.0/255 bound (do not relax the known Glifo discrepancy). Establish VS15/VS16 and ZWJ cluster coverage, compare baselines and advance with an independent shaper, and run negative controls including a verified monochrome font and the `bitmap-color`-disabled build. Exact visual/color correctness and installed Apple sbix/`flip` behavior remain separate. The simple blank/monochrome synthetic witness controls do not replace those tests.

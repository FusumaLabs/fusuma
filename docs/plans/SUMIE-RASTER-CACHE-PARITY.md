# CPU raster endpoint-cache frame parity

The desktop `alloc` rasterizer can retain up to 32 clipped endpoint pairs per row; the fixed/no-alloc and selected embedded-architecture implementations do not use that cache. The library tests in `raster::fill::area_tests` render matched frames through the real Sumie CPU renderer with a test-only, thread-local cache switch. The switch and row instrumentation are absent from ordinary builds.

`full_cpu_frames_match_with_and_without_clipped_endpoint_cache` compares every stored RGBA8 and RGB565 pixel with cache enabled and disabled, for wide and narrow clips. The scene includes translucent diagonal hatches, a true path clip, slanted fills, subpixel translation, and a 544-pixel frame spanning raster chunks. Instrumentation requires both implementations and active rows at 32, 33 and over 33 edges. `full_cpu_frames_keep_true_clips_and_antialiasing_in_both_cache_modes` separately requires a nonrectangular clip's interior, exclusion inside the triangle’s bounding box, and nonbinary edge coverage in both formats, and compares whole frames.

Run (with the repository's locked offline dependencies):

```sh
CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0 cargo test --release --offline --locked -p sumie --features alloc --lib full_cpu_frames_ -- --nocapture
```

These are synthetic, deterministic CPU scenes, not full gallery frames or a Cyberdeck pattern on/off measurement, and not an independent reference for every pixel. Equality does not prove all geometries, retained rendering, GPU behavior, physical presentation, no-alloc behavior, or a performance improvement. The test-only switch is not a public renderer option.

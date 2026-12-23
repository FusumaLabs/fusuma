# Bounded UI damage and Android offset checks

These harnesses are candidates, not verified claims: Kani and a hosted solver
have **not yet run** on them. They call the shipped production functions; no
normal build gains a Kani dependency. Run from an exact, clean source checkout
with the project's pinned Kani toolchain and preserve each verifier verdict,
resource limit, tool version and revision. A timeout, unsupported operation,
missing harness or missing success verdict is not a pass.

| Package / feature mode | Harness suffix | Domain and claimed property if proven |
| --- | --- | --- |
| `fusuma-ui --no-default-features` | `damage_three_rectangles_coverage_and_bounds` | Three nonempty rectangles with coordinates 0–15 and each dimension 1–4. Every input is covered by one retained piece; bounds contain every input; storage never exceeds four pieces. Overlap, touch and disjoint cases are symbolic. |
| `fusuma-ui --no-default-features` | `damage_fifth_disjoint_rect_preserves_coverage` | Five unit rectangles separated by ten pixels, translated together by 0–7. The fifth insertion exercises full-capacity joining and preserves per-input coverage and bounds. |
| `fusuma-platform-desktop --no-default-features` | `android_utf8_utf16_boundaries_round_trip` | Every byte offset 0–9 and UTF-16 offset 0–6 for fixed `aé😀b`. Both real translation helpers accept exactly the valid boundaries, reject split surrogate/UTF-8 and out-of-range values, and round-trip accepted offsets. |

Harnesses are nested at `pieces::kani_damage` and
`editor_bridge::android::kani_android_offsets`, respectively. The CI driver
must run each selected harness separately (and verify that it found it); host
build prerequisites may differ from the small no-std engine proofs. Retain the
ordinary tests `bounded_damage_witnesses_really_exercise_join_and_capacity_paths`
and `utf16_offset_witnesses_include_multibyte_and_split_surrogate` as concrete,
nonvacuous controls.

The damage representation deliberately does **not** clip to a viewport. These
proofs do not claim clipping, pixel rendering, failed-frame retry, unbounded
sequence coverage or correctness at saturating coordinate extremes. The Android
proof does not quantify all text, execute JNI, cover editing or selection state,
or test thread schedules; Shuttle and device tests are separate.

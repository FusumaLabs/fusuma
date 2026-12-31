# Gallery state inventory (not visual acceptance)

`nu --no-config-file scripts/visual/gallery_state_inventory.nu` emits a
40-cell JSON inventory for the existing native CPU **Buttons** capture recipe:
Fusuma (tonal) and Cyberdeck (hard-edged), light and dark, wide 1024×600
and narrow 360×640, and post-selection, hover, pressed, focus and disabled
states. `nu --no-config-file scripts/tests/test_gallery_state_inventory.nu`
checks the cross-product, known gaps, recipe metadata and producer declarations.

The current recipe lists **five** post-selection image cells: both designs in
both modes wide, and narrow dark Fusuma. The remaining **35** are open: narrow
light Fusuma; narrow Cyberdeck in both modes; and all 32 hover, pressed,
focus and disabled cells. Post-selection is not necessarily a neutral default:
the existing navigation helper may have focused a sidebar item. The inventory
does not equate any source-level event test with a screenshot of that state.

The inventory imports the actual image and producer lists from
`native_gallery_polish.nu` and checks them against an explicitly reviewed mapping;
it also requires one exact `#[test]` producer declaration per recipe entry in
`examples/gallery/src/lib.rs`. Changed, duplicate, missing, or mislabeled
recipes fail closed until the mapping is reviewed. This is intentionally a
source-level drift check: a declaration's presence does **not** establish its
body, that a test was compiled or selected, that a screenshot was produced, or
that the recipe labels match what the producer actually painted. A code comment
could even contain a declaration-looking line. Review the producer bodies when
changing the recipe; neither this check nor its synthetic controls execute them.

`recipe-only` means *planned by the recipe*, never captured, inspected or
approved. Run the separate [native capture recipe](NATIVE-GALLERY-POLISH-CAPTURE.md)
with an independently bound test binary, decode and inspect real images, and
record exact hashes and visual observations. Also check default and extreme
shape/density/scale settings, other components and platforms, and real keyboard,
pointer and accessibility behavior. Nothing in this inventory proves those
requirements or renderer correctness.

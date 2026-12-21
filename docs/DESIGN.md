# Design files (OpenPencil and Figma)

The design is data, and the data is the source. **The palettes** (`design/palettes/<name>/*.tokens.json`, 27 of them, 16 colour roles in
dark and light) are written by hand; `nu scripts/design.nu generate` makes `crates/fusuma-ui/src/generated.rs` (the `Palette`
constants) from them, and the toolkit paints with that. **The numbers of each system** (spacing, radii, text sizes, fonts, control sizes, elevation, motion, decoration) are in
`design/systems/<system>.toml`, also hand-written and also generated into `generated.rs` (a `Theme` without hooks). The tokens of
the two systems (`design/tokens`) and the written spec are made from the compiled constants, so they cannot drift from the source.
Only the **hooks** (what a button, a list row, a tab and a panel look like in each state) are code, in `fusuma.rs` and `cyberdeck.rs`.

Change a colour: edit the palette's token file, `nu scripts/design.nu generate`, then `nu scripts/design.nu tokens` (the system tokens
and the spec that quote it) and commit. A test (`design`) fails when the compiled constants differ from the files, and `design.nu
check` (CI) fails when `generated.rs` is stale. Two systems are described: **cyberdeck**
(`Theme::CYBERDECK`) and **fusuma** (`Theme::FUSUMA`, sumi and washi with a vermilion accent).

| path | what | tracked |
| --- | --- | --- |
| `design/tokens/<system>/<system>.tokens.json` | tokens of the dark mode (the default mode), W3C design-token format | yes |
| `design/tokens/<system>/<system>-light.tokens.json` | the same tokens with the light colours | yes |
| `design/palettes/<palette>/<palette>[-light].tokens.json` | **the source**: the 16 colour roles of each of the 27 palettes, dark and light; one collection `palette-<name>` each, drawn on the Palettes page | yes |
| `design/systems/<system>.toml` | **the source** of a system's numbers: spacing, radii, text sizes, fonts, sizes, elevation, motion, decoration | yes |
| `crates/fusuma-ui/src/generated.rs` | the `Palette` constants and each system's `Theme` (without hooks), made from the two sources above by `design.nu generate` (do not edit) | yes |
| `design/components.toml` | **the source** of the component spec: every function `fusuma::reactive` exports, its group, kind (drawn, layout, behaviour), the tokens it paints with, what it looks like and the gallery page that shows it | yes |
| `design/components.json`, `design/spec/components.md` | the catalog as data and as a written spec, made from `components.toml` by the test `design_catalog` (`nu scripts/design.nu components`) | yes |
| `design/spec/<system>.md` | written spec: colour roles with contrast, typography, spacing and shape, motion, decoration and its fallbacks, widgets | yes |
| `design/build.js` | the drawing of the `.fig` (Figma Plugin API, run by `openpencil eval`) | yes |
| `dist/design/fusuma.fig` | design file for [OpenPencil](https://github.com/open-pencil/open-pencil), opens in Figma-compatible tools | no, build it |
| `crates/fusuma-ui/tests/design.rs` | the generator, and the test that fails when the tracked files are stale | yes |
| `scripts/design.nu` | `tokens`, `build`, `verify`, `check` | yes |

The tokens of a system hold, besides the 16 colour roles and the numbers: the roles other systems name (`on-surface`, `outline`, `outline-variant`, `focus-ring`, `link`, `selection`, `scrim` and five `surface-container-*` steps, aliases or mixes of the 16, as in dodai-ui and Material), a `button` group (fill, outline and text of the primary, secondary and ghost button in idle, hover, pressed and disabled, with the radius) and an `item` group (the chosen, idle, hover and pressed list row). They are read from the theme's own hooks, so they are what the toolkit paints. A colour with an alpha is written `#rrggbbaa`.

A host surface (`Kind::Surface`, the `host_surface` view) has no design: it draws nothing, and the host fills it. The design
files describe only what the toolkit draws.

## Material baseline roles

`Palette::MATERIAL3` supplies the seed 6750A4 baseline light and dark colours and a shared `&'static M3Pair`; it is not yet in the existing palette switcher. Runtime colour generation needs a separate ownership design (M4b). Other palettes have `m3: None`: `M3Roles::derive` supplies a Fusuma fallback, not an M3 tonal scheme. Each mode with explicit roles must provide all 23 in an `m3` group. `Colors` stays at 16 roles; token export adds the missing roles and preserves the existing derived aliases. Changing an accent clears explicit M3 roles, since they would no longer describe the changed colours.

The baseline uses dodai's colour tokens except the Fusuma success, warning and info colours, which are not M3 roles. Inter remains in use; Roboto Medium is a later package. The system keeps Fusuma's current sizes and has no Material hooks yet. M3 sizes are planned only for Comfortable density. The colour list and values have not been independently verified on m3.material.io.

## Density

`Theme::with_density(Density::Comfortable)` keeps the original touch-sized controls (44 px in the standard designs).
`Density::Compact` is for pointers: controls are 32 px, list/tab/menu rows 36 px, and component padding moves down one
spacing step. An icon-only button is its icon plus `space.sm` on each side, at least 24 px. The compact numbers live in
`[density.compact]` in each design TOML; `Theme::control()` and `Theme::row()` select them. Explicit sizes, images,
progress tracks and static content are not subject to the 24 px interactive-target minimum.

Desktop and web send Compact at startup; Android sends Comfortable. A `[theme] density = "comfortable"` or `"compact"`
in `fusuma.toml` overrides the host. A desktop window does not switch density when touch is detected. Other hosts keep
Comfortable; an `App` can accept the host's `density` hook (the default ignores it).

For gallery comparisons, set `FUSUMA_SHOWCASE_PNG=<directory>` and optionally `FUSUMA_SHOWCASE_COMFORTABLE=1` when
running `cargo test --release -p fusuma-gallery`. The latter changes only the full-design render tests.

## The design file

One variable collection per system (a folder), one mode per theme (a file): colours (`color/*`), spacing, radii, text sizes,
sizes (control height, border, indicator, track height, elevation), the decoration rules (`decor/ticks`, `decor/hatch`,
`decor/dots`), motion milliseconds and the font families. Switching a mode recolours everything bound to variables. Pages per
system:

| page | what it draws |
| --- | --- |
| Palettes | one page: a dark and a light row of 16 swatches for each of the 27 palettes, bound to that palette's variables |
| Foundations | the 16 colour roles as swatches, the type scale, spacing bars, radii |
| Components | a card for every component of the catalog (its name, kind, look, and the tokens it paints with as swatches and chips, bound to the variables) |
| Controls | buttons (primary, hover, pressed, secondary, disabled), the chosen and the idle list row (hatched in cyberdeck, a seal bar in fusuma), the dotted progress bar at three values, the progress round the frame, a card and a dialog with corner ticks (cyberdeck) or an outline on a sheet of paper (fusuma) |

Fills, strokes, radii and sizes are bound to variables. The decoration is drawn from the `decor/*` numbers, so a system with
a design without it (none today) shows solid fills and plain bars.

## Regenerate

```sh
just design                  # tokens and spec, the .fig, verify
nu scripts/design.nu tokens  # design/tokens and design/spec, from Theme and Palette
nu scripts/design.nu build   # dist/design/fusuma.fig (needs bun: runs @open-pencil/cli)
nu scripts/design.nu verify  # the .fig carries exactly the token variables
nu scripts/design.nu check   # tracked tokens and spec are up to date (no bun)
```

Run `nu scripts/design.nu tokens` and commit the result after changing a colour, a size, a hook or the decoration.

## What CI checks

| check | where | catches |
| --- | --- | --- |
| tokens and spec equal what `Theme` and `Palette` generate | `cargo test --workspace` (so `just check-all`), `design check` | a changed constant with stale files |
| the widget table is made by calling the theme's own hooks | same test | a hook change the spec does not say |
| the pixels: tick arm, hatch step and dot step on the real renderer | `the_pixels_are_what_the_spec_says` | a painter that stops following `decor` |
| the `.fig` carries every token by name and default-mode value, and a Foundations and a Controls frame per system, every palette's colours as variables, a row per palette and mode on the Palettes page, and the drawn tick arm, hatch step and dot step equal `decor/*` (`design/check.js` reads the built file) | the `design files` job (GitHub and Gitea): `design build` then `design verify` | a stale or broken `build.js`, a token the file lacks |

The job uploads the `.fig` as an artifact on GitHub. The drawing is checked by measurement, not pixel by pixel: the sheet is laid out for reading, not as a screenshot of the toolkit,
so a pixel diff would not be meaningful. The pixel check is the Rust test above, on the toolkit's own render.

## Keeping it aligned

- **Tokens** are the contract: `verify` fails when the `.fig` has a different number of variables than the token files.
- **New system**: add it to `systems()` in `crates/fusuma-ui/tests/design.rs`.
- **New decoration or token**: add it to `numbers()` there, then draw it in `design/build.js` from the variable.
- The cyberdeck definition itself is in `crates/fusuma-ui/src/cyberdeck.rs` (palette, fonts, tokens, decoration, hooks), apart from
  the widgets, so it can move to dodai-core later and a generator write the constants.

## Limits

Corner ticks, the hatch and the frame progress are drawn from rectangles and one vector, as the toolkit draws them; the `.fig`
does not animate them. The font is JetBrains Mono when the editor has it, Inter otherwise.

## Components are specified first

`design/components.toml` is the spec of the components, and the code is held to it (`crates/fusuma/tests/design_catalog.rs`, part of `design.nu check`):
a function exported by `fusuma::reactive` that is not in the catalog (or in its `helpers` list) fails the test, so does a catalog entry the
toolkit no longer exports, a token the entry names that either system lacks, a gallery page that does not exist, and a drawn component the gallery never
calls. `design.nu verify` fails when the `.fig` has no card for a component. To add a component: write it, add its entry (group, tokens, look, page), run `nu scripts/design.nu components`
and `nu scripts/design.nu build`. The cards describe each component; drawing every component as it looks (as the Controls page does for buttons, rows and cards) comes component by
component, and the gallery is then compared with the sheet.

### Viewport orientation gizmo

The visual reference is the Dodai UI Bevy `AxisGizmo` at Dodai UI revision `4adb6dd1` (`crates/dodai-bevy/src/gizmo.rs`), with geometry from `crates/dodai-core/src/orientation.rs`. Dodai's `docs/DESIGN.md` and `scripts/design/check-axis-effects-static.js` define a static yaw-zero, pitch-zero cross-check for the axis positions, depth order, stems, caps, rings, and Home placement. That fixture does not establish live Bevy appearance or behavior.

- Use a 130 px logical reference square. Relative to its side, projection reach is 29%, positive cap diameter 20%, negative ring diameter 14%, stem width 3% (minimum 3 px at reference scale), Home diameter 23%, and zoom diameter 20%. Positive ends are filled and negative ends are hollow; paint from farthest to nearest and pick the foremost visible end. Round only when mapping to the target pixel grid.
- Place Home at upper left, zoom out at lower left, and zoom in at lower right, on diagonals of the reference circle. Each center is offset along both coordinates by `side / (2 × √2)` from the center. Zoom uses round icon buttons with `−` and `+`, not visible text labels. If zoom is unsupported, omit both buttons. Keep the semantic button names **Home**, **Zoom out**, and **Zoom in**.
- Match the Bevy reference for the backdrop, axis paints and idle, hover, and pressed treatment on the default viewport. Preserve a visible keyboard focus indication. The viewport app owns the camera; the gizmo emits selection, orbit, Home, and zoom actions. Rendering, input and accessibility share one geometry; clipped or covered controls must not take pointer hits.
- Verify the design against rendered reference and Fusuma captures with the same camera, scale and backdrop, including 1× and 2× and overlapping axes. Check zoom, Home, hover, press, and keyboard focus separately. Document any deliberate default-axis, token, or rasterization differences; a static geometry test alone is not visual sign-off.

**Implementation status (not visual acceptance):** the native composable control currently uses the host's axis mask; the example uses Bevy's five-axis default (omitting −Z), while hosts may opt into all six. Its integer raster geometry and rounded pixels are not Bevy's float layout. The body maps X/Y/Z to Fusuma danger/success/primary, uses a 72%-alpha surface disc with a strong border, 55%-alpha negative stems, and an 85%-alpha raised Home fill at rest. The actual result depends on the renderer's alpha support. Fusuma's home outline icon, text/font and contrast-derived axis label ink are not guaranteed to match Dodai's icon or theme ink. These source-level matches do not establish rendered parity.

Home and each axis are separate semantic children, while the body paints the geometry; the current composed widget draws child hover/press outlines rather than Bevy's axis/Home fill treatments. Four visible orbit controls remain for keyboard and assistive discoverability; Bevy has none. The example now opts into separately focusable circular zoom children embedded at the lower diagonals; hosts can retain the legacy rectangular zoom row via `Parts::buttons()`. The embedded controls win pointer routing over axes because they are added last; their geometry, circular hit shapes and paint share rounded pixel bounds, and no zoom nodes are supplied when unsupported. The backdrop/overall opacity options are not exposed. Further parity work must resolve shared axis/Home paint state and front-to-back overlap while retaining zoom clipping, focus and semantic order; it must not remove keyboard or assistive access. Do not mark the visual gate complete until those gaps and the rendered-reference comparison above have been addressed.

This low-level widget is not a `fusuma::reactive` export and has no gallery preview; it is therefore not an entry in the generated component catalog. Add one only with a real supported reactive component and gallery preview, following the `design_catalog` contract.

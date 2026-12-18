# Material 3: the map (package M0, 2026-12-17)

Read-only work. No code was written, built or run. This file is the input of M1 to M4 in [POLISH.md](POLISH.md).

## What was read, and what could not be

| Source | Used for | Limit |
|---|---|---|
| `docs/plans/POLISH.md`, `docs/DESIGN.md`, `design/systems/*.toml`, `design/components.toml`, `crates/fusuma-ui/tests/design.rs` (the `derived` roles), `crates/fusuma-fonts` | what Fusuma has | A row says "have" when the catalog names the component; I did not open each widget to count its variants. |
| dodai-ui `dist/design/material/material.tokens.json` (light) and `material-dark.tokens.json` | every hex below | Observed. |
| dodai-ui `dist/design/spec/material.md`, `docs/M3_COVERAGE.md`, `crates/dodai-core/src/material/spec.rs` | shape scale, type scale, state layers, sizes | Observed. The spec file lists tokens only; the type scale and state layers are in the Rust file. |
| dodai-ui `docs/m3/snapshots/*.txt` (34 pages) | what m3.material.io says | These are text copies of m3.material.io. They give dp sizes, corner radii and the state-layer percents. They give **no** elevation table, no type scale, no colour values. |
| https://m3.material.io | the winner on a disagreement | **Not opened.** This thread has no browser tool and the site is JS-rendered. Where this file says "M3 says", it means the snapshots. Anything marked *(unverified)* is from the repo's own plans or from memory and must be checked on the site before M2 uses it. |

dodai's own coverage file says its values come "from the material-web component tokens and from memory". So the snapshots
are the only second source here.

## 1. Coverage: every component on the m3.material.io components list

The list is the 34 pages dodai follows (`docs/m3/refs.toml`) plus Segmented buttons (the old page; M3 now says
connected button group). Status: **have** = a Fusuma view does it and only the look changes; **partly** = a view exists
but a named part of M3 is missing; **new** = no view. "Expressive" items are marked; they come after the baseline.

| M3 component | Status | Fusuma view (`fusuma::reactive`) | What is missing |
|---|---|---|---|
| App bars: top (centre, small, medium, large) | partly | `top_bar` | medium and large collapsing bars, scrolled tint |
| App bars: bottom | new | (`toolbar` is nearest) | bottom app bar with FAB slot |
| Badges | have | `badge`, `icon_badge` | M3 sizes (6 dp dot, 16 dp large) to check |
| Buttons: elevated, filled, tonal, outlined, text | partly | `button` (primary, `tonal`, secondary, ghost, danger), `elevated` | M3 names and shapes (pill, 40 high) are M2 |
| Buttons: XS to XL, shape toggle (Expressive) | new | none | size scale, square/round toggle |
| Button groups: standard, connected | partly | `button_group`, `toggle_group` | per-size gaps, round and square connected groups (Expressive) |
| Segmented buttons (old page) | have | `segmented` | none beyond the look |
| Split button | have | `split_button` | M3 inner radii by size |
| FAB: small, regular, large | partly | `fab` | the three sizes and the colour variants (to check) |
| FAB: extended | partly | `fab` | label variant (to check in code) |
| FAB menu | new | none | |
| Icon buttons: standard, filled, tonal, outlined, toggle | partly | `button` with an icon and no label | toggle state, the four looks, 48 dp hit area |
| Cards: elevated, filled, outlined | have | `card`, `elevated` | the three looks as variants |
| Carousel | have | `carousel` | multi-browse, hero layouts (to check) |
| Checkbox | have | `checkbox` | 18 dp box, 2 dp corner, 40 dp state layer, 48 dp target |
| Chips: assist, filter, input, suggestion | partly | `chip`, `chip_group`, `tag`, `tag_field` | four kinds with icons, 32 dp height, 8 dp corner |
| Date pickers: docked, modal, range, input | partly | `calendar` | range, text input, year/month chooser (to check) |
| Dialogs: basic, full-screen | have | `dialog` | icon header, 28 dp corner, 280 to 560 dp width, full-screen variant |
| Divider | have | `divider` | inset variants |
| Lists: 1, 2, 3 line | partly | `item`, `key_value`, `tile` | leading and trailing slots, overline, selected corner 16 dp |
| Loading indicator | partly | `spinner`, `loading` | the morphing shapes (Expressive) |
| Menus | have | `menu` | submenu, leading icon, 4 dp corner, 112 to 280 dp width |
| Navigation bar | have | `navigation_bar` | pill indicator 64x32, badge slot, 80 dp height |
| Navigation drawer | have | `navigation_drawer`, `nav_pane`, `nav_pane_push` | 360 dp, 56 dp items, 28 dp item corner |
| Navigation rail | have | `navigation_rail` | 80 dp width, indicator, menu and FAB slot |
| Progress: linear, circular | partly | `progress`, `gauge`, `spinner` | 4 dp thickness, gap and stop dot; wavy and variable thickness (Expressive) |
| Radio button | have | `radio` | 20 dp icon, 40 dp state layer |
| Search: bar, view | partly | `search_bar`, `command_palette`, `combobox` | full-screen search view, 56 dp bar |
| Sheets: bottom | have | `bottom_sheet` | drag handle, 640 dp max width |
| Sheets: side | have | `side_sheet` | 400 dp, detached variant |
| Sliders: continuous, discrete, range, centred, inset icon | partly | `slider`, `range_slider` | discrete ticks, centred, value label, the Expressive sizes |
| Snackbar | have | `snackbar`, `toast` | inverse-surface colours, 4 dp corner, action and close |
| Switch | have | `switch` | thumb icon, 52x32 track, pressed thumb 28 dp |
| Tabs: primary, secondary | have | `tab`, `tab_bar` | indicator shape, icon tabs, 48 and 64 dp |
| Text fields: filled, outlined | partly | `text_field`, `form_field` | floating label, the two containers, 56 dp, supporting text |
| Time pickers: dial, input | partly | `time_picker` | analogue dial; the step up/down form is not M3 |
| Toolbars: docked, floating, vibrant (Expressive) | partly | `toolbar` | floating and vibrant |
| Tooltips: plain, rich | have | `tooltip`, `rich_tooltip` | 4 dp and 12 dp corners, inverse colours |

Count: 38 rows (34 pages, some split by variant): have 19, partly 16, new 3. "Missing" parts are from the catalog text and the M3 snapshots, not from reading each widget: M3a to M3d re-check each row before work.

Fusuma has more than M3 names (not M3 work, kept as they are): `accordion`, `breadcrumbs`, `pagination`, `steps`, `stepper`,
`table`, `timeline`, `stat_card`, charts, `tree_item`, `otp_input`, `rating`, `swatch_picker`, `file_drop`, `avatar`, `markdown`.

## 2. Token map: M3 role to Fusuma role

Fusuma has 16 colour roles (`background, surface, surface-raised, border, border-strong, text, text-muted, text-disabled,
primary, primary-hover, primary-active, on-primary, danger, success, warning, info`). `design/tokens` also writes 13
**derived** names today (`derived()` in `tests/design.rs`): `on-surface`, `on-surface-variant`, `outline`,
`outline-variant`, `focus-ring`, `link`, `selection`, `scrim` and the five `surface-container-*` steps. They are aliases or mixes
of the 16. They are not stored data, so a palette cannot set them.

Hex: dodai's `material.tokens.json` (light) and `material-dark.tokens.json`. Seed `6750A4`.

### 2.1 What Fusuma has, mapped

| M3 role | Fusuma role | Light | Dark | Note |
|---|---|---|---|---|
| surface (and background) | `background` | `#fef7ff` | `#141218` | dodai calls this `background` too |
| surface-container-lowest | derived, now = `background` | `#ffffff` | `#0f0d13` | M3 has its own value; today's alias is wrong for it |
| surface-container-low | `surface` | `#f7f2fa` | `#1d1b20` | |
| surface-container | derived (mix) | `#f3edf7` | `#211f26` | |
| surface-container-high | `surface-raised` | `#ece6f0` | `#2b2930` | |
| surface-container-highest | derived (mix) | `#e6e0e9` | `#36343b` | |
| outline-variant | `border` | `#cac4d0` | `#49454f` | |
| outline | `border-strong` | `#79747e` | `#938f99` | |
| on-surface | `text` | `#1d1b20` | `#e6e0e9` | |
| on-surface-variant | `text-muted` | `#49454f` | `#cac4d0` | |
| (disabled) | `text-disabled` | `#938f99` | `#79747e` | not an M3 role: M3 disabled is on-surface at 38 % |
| primary | `primary` | `#6750a4` | `#d0bcff` | |
| on-primary | `on-primary` | `#ffffff` | `#381e72` | |
| primary-hover, primary-active | `primary-hover`, `primary-active` | `#5b4599`, `#5b4690` | `#e0d2ff`, `#ab9ad1` | **not** what M3 paints on hover (see 3.2); M3 uses a state layer |
| error | `danger` | `#b3261e` | `#f2b8b5` | |
| success, warning, info | same names | `#146c2e`, `#8a5100`, `#0061a4` | `#7adb8f`, `#ffb870`, `#9ecaff` | dodai extras; **not M3 roles** |
| focus-ring, link | derived (`primary`) | `#625b71` in dodai | `#ccc2dc` in dodai | M3 focus ring is `secondary`; dodai agrees, Fusuma's derived value is `primary` |
| selection | derived | `#6750a447` | `#d0bcff47` | |
| scrim, shadow | derived (`scrim`) | `#000000` | `#000000` | |

### 2.2 What Fusuma lacks (18 roles, plus 3 real container values and 12 fixed roles)

| Group | M3 roles missing | Light | Dark |
|---|---|---|---|
| primary container | `primary-container`, `on-primary-container` | `#eaddff`, `#21005d` | `#4f378b`, `#eaddff` |
| secondary | `secondary`, `on-secondary`, `secondary-container`, `on-secondary-container` | `#625b71`, `#ffffff`, `#e8def8`, `#1d192b` | `#ccc2dc`, `#332d41`, `#4a4458`, `#e8def8` |
| tertiary | `tertiary`, `on-tertiary`, `tertiary-container`, `on-tertiary-container` | `#7d5260`, `#ffffff`, `#ffd8e4`, `#31111d` | `#efb8c8`, `#492532`, `#633b48`, `#ffd8e4` |
| error | `on-error`, `error-container`, `on-error-container` | `#ffffff`, `#f9dedc`, `#410e0b` | `#601410`, `#8c1d18`, `#f9dedc` |
| inverse | `inverse-surface`, `inverse-on-surface`, `inverse-primary` | `#322f35`, `#f5eff7`, `#d0bcff` | `#e6e0e9`, `#322f35`, `#6750a4` |
| surface steps | `surface-dim`, `surface-bright` | `#ded8e1`, `#fef7ff` | `#141218`, `#3b383e` |
| surface values | real values for `surface-container-lowest`, `-container`, `-highest` (today mixes) | see 2.1 | see 2.1 |
| fixed (optional, M4 or later) | `primary-fixed`, `-fixed-dim`, `on-primary-fixed`, `on-primary-fixed-variant`, and the same for secondary and tertiary (12) | `#eaddff #d0bcff #21005d #4f378b` / `#e8def8 #ccc2dc #1d192b #4a4458` / `#ffd8e4 #efb8c8 #31111d #633b48` | identical in dark (fixed roles do not change with the mode, in dodai's file) |
| not stored by dodai | `surface-tint` (= `primary`), `on-background` (= `on-surface`), `surface-variant` (deprecated) | | |

Note on dodai: its `accent` is the M3 `tertiary` (`#7d5260` / `#efb8c8`). Its `on-*-solid` roles for info, success, warning and
danger are the page colour, not M3 roles; ignore them.

### 2.3 How to add them as typed data (proposal, to confirm in M1a)

1. Do **not** widen `Colors` (16 fields, 27 palettes, every host, every `const`). Add one new `Copy` struct
   `M3Roles` of 23 `Color` fields (the 18 missing roles and the five container steps; fixed roles left to M4), in `crates/fusuma-ui/src/palette_m3.rs`.
2. `Palette` gets `pub m3: Option<&'static M3Pair>` where `M3Pair { dark: M3Roles, light: M3Roles }`. `None` for the 28 existing
   palettes. The shared pair keeps `Input::Palette` small and `Copy` without allocation; dynamic ownership is deferred to M4b.
3. `M3Roles::derive(&Colors)` fills any palette that has none. It is today's `derived()` moved into code and extended:
   `secondary = text_muted`, `tertiary = info`, containers by `mix(surface, role, n)`, `inverse-surface = text`. Cyberdeck and
   Glass never call it for painting; only the token export and M2 hooks do. The derive rule is a stated proposal, not M3.
4. Source of truth stays data: an optional `m3` group in `design/palettes/<name>/<name>[-light].tokens.json` (same
   `#rrggbb` strings as dodai). `design.nu generate` writes `Some(...)` when the group is there. A palette with the group
   must give all 23.
5. `design.nu tokens` writes the roles from the stored value when there is one, and from `derive` when not, so
   `design/tokens/*` keeps the same names.
6. The 16 roles of the Material 3 palette come from the table 2.1 (background = M3 surface, surface = container-low,
   surface-raised = container-high). That keeps every existing widget working on it unchanged.

## 3. Numbers: dodai, m3.material.io, and where they differ

### 3.1 Shape scale (dodai `material/spec.rs`, matches the snapshots)

| Step | dp | Used by (dodai roles) |
|---|---|---|
| none | 0 | app bar |
| extra-small | 4 | input (top corners only), menu, tooltip, snackbar |
| small | 8 | chip, tag |
| medium | 12 | card, panel, rich tooltip, small FAB |
| large | 16 | FAB, side sheet |
| extra-large | 28 | dialog, sheet (top), large FAB, carousel |
| full | 9999 | button, icon button, badge, search bar, toolbar, indicator |
| (px) | 2 | checkbox |

The snapshots agree: card 12, chip 8, dialog 28, snackbar 4, menu 4, checkbox 2, drawer item 28, side sheet 16.
Larger Expressive steps (20, 32, 48 dp) are *(unverified)*; the snapshots do not list a scale page.

### 3.2 State layers

| State | dodai | m3.material.io (snapshots) | Differ? |
|---|---|---|---|
| hover | 8 % | 8 % (FAB, icon buttons) | no |
| focus | 10 % | 10 % | no |
| press | 10 % | 10 % | no |
| drag | none | the card and chip pages list a Dragged state; no percent in the text | 16 % is *(unverified)*; POLISH.md M2 says 16 % |
| disabled container | on-surface at 12 % (`#e6e0e91f`) | text says 10 % beside "Disabled" on the icon-button page | unclear; check the site |
| disabled content | on-surface at 38 % (`#e6e0e961`) | not in the text | *(unverified)* |

How dodai paints it: the layer colour is the **content** colour (on-primary on a filled button), mixed at the percent over the
container. Observed: dark filled hover `#c4aff4` is `#d0bcff` with `#381e72` at 8 %. For outlined and text buttons it is the
label colour at `#..14` (8 %) and `#..1a` (10 %). So dodai's `primary-hover` role (`#5b4599`) is **not** the hover paint. M2
must compute states from the layer, not from the `primary-hover` role.

### 3.3 Sizes and heights

| Item | dodai | m3.material.io (snapshots) | Differ? |
|---|---|---|---|
| Button height (small) | 40 (`control-height`) | 40 default; XS 32, M 56, L 96, XL 136 are Expressive | no |
| Button label padding | 24 | 24 default; 16 for the Expressive small button | **yes**: the page says 24 is "not recommended" with Expressive |
| Touch target | 48 | 48 (button groups, icon buttons, checkbox) | no |
| Checkbox box | 20 (`selection-box`) | 18, state layer 40, target 48 | **yes** |
| Radio | 20 | 20, state layer 40, target 48 | no |
| Switch | track 52x32, thumb 16 off / 24 on | track 52x32, thumb 16 / 24, pressed 28 | dodai has no pressed thumb |
| Chip | height 22 (`chip-height`), pad 6 | 32 high, 8 corner, icon 18 | **yes** (the 22 may be dodai's small tag; dodai chip fill uses 16 pad-x) |
| Text field | `control-height` 40 | 56 | **yes**, unless the field has its own height (not seen) |
| Slider | track 6, thumb 16 | the page lists sizes 16/24/40/56/96 and a 4 dp handle | **yes**, check which are baseline |
| Progress thickness | 6 (`bar-thickness`, `slider-track`) | 4 default | **yes** (dodai's coverage file says 4 dp for gpui, the token says 6) |
| Navigation bar | 80 high, indicator 64 wide | not in the snapshot text | *(unverified)* |
| Rail | 80 wide, indicator 56x32 | not in the snapshot text | *(unverified)* |
| Drawer | item 56, max 360 | item 56, width 360, item corner 28 | no |
| Dialog | width 520 | 280 min, 560 max | no (inside the range) |
| Search bar | not a token | 56, 360 to 720 wide | check dodai's value |
| Tabs | not a token | 48 (primary 64 with icon) | check |
| Toolbar | pad 8x4 | 64 high | check |

### 3.4 Type scale (reference only; not painted)

Owner decision for 0.3.0: the TOML's 15 tuples are reference data, not consumed by the theme. Existing roles use the closest Inter Regular/Bold line-height approximation. Fusuma does not implement independent font size, line height, weight 500 or tracking; full metrics and optional Roboto Medium are deferred to POLISH M2b (0.4). The values below come from dodai and remain unverified against the live site's token table.

| Role | Size / line (sp) | Weight | Tracking |
|---|---|---|---|
| display large / medium / small | 57/64, 45/52, 36/44 | 400 | -0.25, 0, 0 |
| headline large / medium / small | 32/40, 28/36, 24/32 | 400 | 0 |
| title large / medium / small | 22/28, 16/24, 14/20 | 400, 500, 500 | 0, 0.15, 0.1 |
| body large / medium / small | 16/24, 14/20, 12/16 | 400 | 0.5, 0.25, 0.4 |
| label large / medium / small | 14/20, 12/16, 11/16 | 500 | 0.1, 0.5, 0.5 |

Where dodai differs from itself: its *token* sizes (`font/size` xs 11, sm 13, md 14, lg 18, xl 24, xxl 34) are a different
scale; only `type_style` is the M3 one. Fusuma today: caption 11, body 15, title 21 (POLISH rule 6 asks for 12, 14/15, 20),
and **Regular and Bold only**; M3 asks for weight 500 on 7 of 15 roles (see question 2).

### 3.5 Elevation

| | dodai | m3.material.io | Differ? |
|---|---|---|---|
| Levels | `soft_elevation = true`, no per-level hook in Material; shadow colour black at 16 % dark / 12 % light | the snapshots only say a hovered FAB is at elevation level 4 | |
| Level to dp | not stated | 0, 1, 3, 6, 8, 12 dp (this is what `docs/plans/ELEVATION.md` says; *unverified* on the site) | |
| Tone | none: a card is a container colour (`#1d1b20`, `#36343b`) | M3 now uses container steps, not an overlay tint | consistent |
| Shadows only on | not stated | not stated | open |

**Owner decision:** use the [current M3 elevation specification](https://m3.material.io/styles/elevation/tokens): surface tint is deprecated, elevation levels 0–5 are tokens, and surface-container roles are chosen independently for each component rather than mapped from its elevation. Keep Fusuma's public three-level `Elevation` API and map Flat/Raised/Lifted to M3 levels 0/1/3; add level data without breaking it. Use shadows where the component needs separation.

### 3.6 Every place dodai and m3.material.io differ (summary)

| # | Difference | Source |
|---|---|---|
| 1 | Checkbox box 20 vs 18 dp | 3.3 |
| 2 | Chip height 22 vs 32 dp | 3.3 |
| 3 | Text field 40 vs 56 dp | 3.3 |
| 4 | Button label padding 24 vs 16 dp (Expressive small) | 3.3 |
| 5 | Progress thickness 6 vs 4 dp | 3.3 |
| 6 | Slider track and thumb sizes | 3.3 |
| 7 | No pressed switch thumb (28 dp) | 3.3 |
| 8 | No drag state layer | 3.2 |
| 9 | `primary-hover` / `primary-active` roles are not the M3 hover paint | 3.2 |
| 10 | dodai `surface` is M3 `surface-container-low`, its `background` is M3 `surface` (naming, not a value) | 2.1 |
| 11 | dodai `text-disabled` has no M3 role | 2.1 |
| 12 | Fusuma derives `surface-container-lowest` as `background`; M3 has a separate value | 2.1 |
| 13 | Time picker: Fusuma has step buttons, M3 has dial and input | 1 |

m3.material.io wins in all 13. Items 1 to 8 rest on the snapshots; 9 to 13 are about naming and derivation, not the site.

## 4. M1 to M4: order and size

Order (after P1 and P3, as POLISH.md says): **M1, then M2, then M3, then M4.** G1 can run beside M1. Size: S = one worker, one
sitting; M = one worker, a day; L = split before starting. Each package is checked against the POLISH rules. Cyberdeck
and Glass are untouched.

| | Package | Size | Files | Done-check |
|---|---|---|---|---|
| [x] | **M1a. Role data** (`b0857de`, `6bbce95`). `M3Roles`, `Palette.m3: Option<&'static M3Pair>`, `M3Roles::derive`, the generator reads an optional `m3` group (section 2.3). The 28 existing palettes stay `None` | M | `crates/fusuma-ui/src/{theme,palette_m3}.rs`, `crates/fusuma-ui/tests/design.rs`, `scripts/design.nu` | existing derived aliases are kept; a test compares all five fallback container steps with the earlier `derived()` in both modes |
| [x] | **M1b. The baseline palette** (`b0857de`, `6bbce95`). `design/palettes/material3/material3[-light].tokens.json` with the 16 roles (table 2.1) and the `m3` group (23 roles, 2.2), hex from dodai except the three Fusuma status extras; `design/systems/material3.toml` copied from `fusuma.toml` with the numbers of M2 left at today's values; `Theme::MATERIAL3`; added to `systems()` | M | `design/palettes/material3/`, `design/systems/material3.toml`, `crates/fusuma-ui/src/{generated,theme}.rs`, `scripts/design.nu`, `design/tokens` | `design.nu check` clean; a test that each of the 23 roles equals dodai's hex, light and dark |
| [x] | **M1c. Contrast** (`b0857de`, `6bbce95`). The contrast table in `design/spec/material3.md` for the mapped role pairs (on-X on X, on-X-container on X-container, on-surface on each container, outline on surface; full M3 pair list unverified) | S | `crates/fusuma-ui/tests/design.rs`, `design/spec/material3.md` | every pair at least 4.5 (3.0 for outline and large text); the table is in the spec |
| [ ] | **M2a. State layers.** `StateLayer {hover 8, focus 10, press 10, drag 16}` in permille in the design TOML (`[state]`), a `state_layer(base, content, state)` function, used by the Material 3 hooks instead of `primary-hover` | S | `design/systems/material3.toml`, `crates/fusuma-ui/src/{theme,material3}.rs` | a test of the filled dark hover `#c4aff4` and press `#c1acf1` from `#d0bcff` and `#381e72`; focus ring is `secondary` |
| [ ] | **M2b. Shape scale.** `[shape]` 0/4/8/12/16/28/full in the TOML, a `ShapeRole` to step table (3.1) in `material3.rs`; `radius` of buttons, cards, dialogs, sheets, menus, chips, fields read it | M | `design/systems/material3.toml`, `crates/fusuma-ui/src/{shape,material3,widgets}.rs` | renders of Buttons, Controls, Navigation pages; a test per role |
| [ ] | **M2c. Sizes.** Button 40, text field 56, chip 32, checkbox 18, switch 52x32 (thumb 16/24/28), progress 4, nav bar 80, rail 80, drawer 360; the 48 dp hit area apart from the paint | M | `design/systems/material3.toml`, `crates/fusuma-ui/src/{theme,widgets,layout}.rs` | a test that the hit rect of each is at least 48 while the paint is smaller; renders |
| [ ] | **M2d. Type scale.** 15 roles (3.4) in the TOML, `Theme::type_role(role)`, the font answer of question 2 | M | `design/systems/material3.toml`, `crates/fusuma-ui/src/{theme,generated}.rs`, `crates/fusuma-text`, `crates/fusuma-fonts` | a test of the table; Text page render in dark and light |
| [ ] | **M2e. Tonal elevation.** Levels 0–5 as data; choose surface roles per component independently, without deprecated primary tint. Map the existing three levels to 0/1/3 (3.5). | M | `crates/fusuma-ui/src/{elevation,theme}.rs`, `design/systems/material3.toml` | renders; level and component-role regressions |
| [ ] | **M3a. Buttons and selection.** Five buttons, icon buttons (four looks, toggle), switch with thumb icon, checkbox, radio, chips (four), FAB and extended | L (split in two) | `crates/fusuma/src/reactive/{widgets,more,components}.rs`, `crates/fusuma-ui/src/{material3,widgets}.rs` | each in the gallery, dark and light, Compact and Comfortable |
| [ ] | **M3b. Inputs.** Text field (filled, outlined, floating label, supporting text), search bar and view, slider (discrete, centred, range) | M | `reactive/{widgets,leaf}.rs`, `textinput.rs`, `crates/fusuma-ui/src/material3.rs` | gallery pages, dark and light; the label floats on focus and on text |
| [ ] | **M3c. Navigation.** Navigation bar (pill indicator), rail, drawer, top app bar (small, medium, large), bottom app bar, tabs (primary, secondary) | L (split in two) | `reactive/{navpane,components,more}.rs`, `crates/fusuma-ui/src/material3.rs` | gallery Navigation page, both modes |
| [ ] | **M3d. Surfaces.** Dialog (basic, full-screen), bottom and side sheet, snackbar, menu, tooltip (plain, rich), cards (three), lists (1, 2, 3 line), divider, badge, progress (linear, circular), time and date pickers (dial) | L (split in three) | `reactive/*.rs`, `crates/fusuma-ui/src/{dialog,toast,menu,material3}.rs` | gallery pages, both modes |
| [ ] | **M4a. Expressive.** Button sizes XS to XL, shape toggle, wavy and variable progress, loading morph, floating and vibrant toolbar, FAB menu | L (own plan first) | as M3 | a plan file, then packages |
| [ ] | **M4b. Dynamic colour.** Seed to HCT tonal palettes to `M3Roles` (the 23 plus the fixed 12): `Palette::material(seed, dark)`; seed picker in the gallery | L | `crates/fusuma-ui/src/{hct,palette_m3}.rs` | same hex as Google's reference for ten seeds, including `6750A4` = the baseline above |

M1 verification: `nu scripts/design.nu check` (9 design and 3 catalog tests), workspace clippy with all targets and
`-D warnings`, and release workspace tests pass. The material role-pair test covers 27 pairs in both modes (4.5:1 for
text and 3:1 for the outline); all pass for dodai's baseline. The static pair keeps `Input` at most 160 bytes in its
regression test. The layout gate was not run: it formats the whole workspace while G1/P4 are still editing shared files.
Existing gallery renders were not compared and the result is visually unverified.

POLISH.md has M4 as "dynamic colour" only; Expressive is split off here as M4a. If the owner wants M1 to M3 first, M4 stays
as written. M4b must first design ownership for runtime HCT pairs: M1 stores a static reference to avoid making every
`Input` large. A host-owned table or handle is a possible approach; do not leak a pair per seed.

## 5. Owner decisions and remaining questions

For M1 and M2: keep Inter for now; Roboto Medium is a later package. Success, warning and info keep Fusuma's existing
(non-M3) colours rather than dodai's extras. Apply M3 sizes only in Comfortable density for now. There are 28 existing
palettes, not 27. The baseline palette is available as `Palette::MATERIAL3` but is not in the existing switcher, preserving
its order. The baseline colours and the role-pair list have not been independently checked on m3.material.io.

| # | Question | What I found | My lean |
|---|---|---|---|
| 1 | **Which font for Material 3?** | `crates/fusuma-fonts` links **Inter** and **JetBrains Mono** by default (`preset-fusuma`). Roboto and Roboto Mono are in the crate (`roboto`, `roboto-mono`, `preset-material`) but **opt-in**, not linked by default. | Roboto for the Material 3 design (it is what M3 is drawn in), Inter as the fallback. Costs 124 KB of flash with Bold (README sizes). |
| 2 | **Weight 500.** M3 uses Medium for title medium and small, and the three label roles. | The fonts catalog gives Regular and Bold only (`fonts/roboto/{regular,bold}.ttf`), and `Font` has `Sans`, `SansBold`. Roboto's source is a variable font, so a 500 instance can be cut (`scripts/fonts.nu fetch` cuts static instances). | Add `SansMedium` (a third face, about 60 KB), or draw 500 as Bold on e-paper and the bitmap path. |
| 3 | **A separate design or a palette?** | POLISH says a new design (`material3.toml`). The palette half could also be offered on the Fusuma design. | Both: the palette as a palette (cheap), the shapes and sizes in the design. |
| 4 | **Baseline only, or Expressive too?** | dodai did Expressive from memory ("unverified"). The snapshots do list Expressive sizes, so it can be built. | Baseline first (M1 to M3), Expressive as M4a. |
| 5 | **Does Material 3 follow Density?** | M3 is 40 dp with a 48 dp target. Fusuma Compact is 32 and Comfortable 44. | Comfortable = M3 numbers (40 paint, 48 hit); Compact = one step less (32 paint, 48 hit kept for touch only). |
| 6 | **`success`, `warning`, `info` in Material 3.** M3 has no such roles. | dodai adds them (`#146c2e`, `#8a5100`, `#0061a4`). Fusuma widgets (`alert`, `banner`, `badge`) need them. | Keep dodai's values, mark them "extra, not M3". |
| 7 | **Can someone open m3.material.io** and confirm the *(unverified)* items (type scale, elevation dp, drag 16 %, Expressive corner steps, nav bar and rail sizes) before M2? | I could not. | Yes, a 30-minute check; the answer goes into 3.4 and 3.5 here. |
| 8 | **Icons.** M3 uses Material Symbols; Fusuma links Lucide (`fusuma-icons`). | Not checked in code beyond `design.rs` (`Font::Icons` = Lucide). | Keep Lucide; list the Material Symbol names M3 pages need (check, chevron, menu, close) in M3a. |

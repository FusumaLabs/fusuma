# Material 3 baseline design spec

Material 3 baseline sizes, shape and state tokens; Inter line-height approximations. The 15 reference type tuples are not painted; full typography metrics and Roboto Medium are deferred.

Generated from `Theme` and `Palette` by `crates/fusuma-ui/tests/design.rs`; do not edit. The tokens are in `design/tokens/material3/`, the design file is built with `nu scripts/design.nu build`.

## Colour roles

| role | dark | light | contrast dark | contrast light |
| --- | --- | --- | --- | --- |
| `background` | `#141218` | `#fef7ff` | 1.0 | 1.0 |
| `surface` | `#1d1b20` | `#f7f2fa` | 1.1 | 1.0 |
| `surface-raised` | `#2b2930` | `#ece6f0` | 1.3 | 1.2 |
| `border` | `#49454f` | `#cac4d0` | 2.0 | 1.6 |
| `border-strong` | `#938f99` | `#79747e` | 5.9 | 4.3 |
| `text` | `#e6e0e9` | `#1d1b20` | 13.2 | 15.5 |
| `text-muted` | `#cac4d0` | `#49454f` | 10.0 | 8.5 |
| `text-disabled` | `#79747e` | `#938f99` | 3.8 | 2.9 |
| `primary` | `#d0bcff` | `#6750a4` | 10.0 | 5.8 |
| `primary-hover` | `#e0d2ff` | `#5b4599` | 13.1 | 7.2 |
| `primary-active` | `#ab9ad1` | `#5b4690` | 7.3 | 7.3 |
| `on-primary` | `#381e72` | `#ffffff` | 7.7 | 6.4 |
| `danger` | `#f2b8b5` | `#b3261e` | 10.0 | 5.9 |
| `success` | `#5ac576` | `#007d37` | 7.9 | 4.8 |
| `warning` | `#f0b135` | `#8e6402` | 9.0 | 4.8 |
| `info` | `#61b0fe` | `#006ebe` | 7.4 | 4.8 |

Contrast is the WCAG ratio of the colour against the surface it is read on (`on-primary` on `primary`, outlines and fills against the page).

## Material role-pair contrast

WCAG sRGB contrast, before rounding; 4.5:1 for text, 3:1 for functional outlines. Baseline values are from dodai; the role list was not checked on m3.material.io.

| pair | minimum | dark | light |
| --- | ---: | ---: | ---: |
| on-primary / primary | 4.5 | 7.715 | 6.441 |
| on-primary-container / primary-container | 4.5 | 7.232 | 13.319 |
| on-secondary / secondary | 4.5 | 7.735 | 6.453 |
| on-secondary-container / secondary-container | 4.5 | 7.187 | 13.240 |
| on-tertiary / tertiary | 4.5 | 7.754 | 6.466 |
| on-tertiary-container / tertiary-container | 4.5 | 7.199 | 13.182 |
| on-error / error | 4.5 | 7.663 | 6.536 |
| on-error-container / error-container | 4.5 | 7.166 | 12.775 |
| inverse-on-surface / inverse-surface | 4.5 | 10.168 | 11.654 |
| inverse-primary / inverse-surface | 4.5 | 4.970 | 7.730 |
| on-surface / surface | 4.5 | 14.346 | 16.231 |
| on-surface-variant / surface | 4.5 | 10.906 | 8.882 |
| on-surface / surface-dim | 4.5 | 14.346 | 12.209 |
| on-surface / surface-bright | 4.5 | 8.897 | 16.231 |
| on-surface / surface-container-lowest | 4.5 | 14.903 | 17.075 |
| on-surface / surface-container-low | 4.5 | 13.175 | 15.478 |
| on-surface / surface-container | 4.5 | 12.574 | 14.853 |
| on-surface / surface-container-high | 4.5 | 11.079 | 13.939 |
| on-surface / surface-container-highest | 4.5 | 9.469 | 13.175 |
| on-surface-variant / surface-dim | 4.5 | 10.906 | 6.681 |
| on-surface-variant / surface-bright | 4.5 | 6.764 | 8.882 |
| on-surface-variant / surface-container-lowest | 4.5 | 11.329 | 9.344 |
| on-surface-variant / surface-container-low | 4.5 | 10.016 | 8.470 |
| on-surface-variant / surface-container | 4.5 | 9.559 | 8.128 |
| on-surface-variant / surface-container-high | 4.5 | 8.422 | 7.628 |
| on-surface-variant / surface-container-highest | 4.5 | 7.198 | 7.210 |
| outline / surface | 3.0 | 5.870 | 4.328 |

## Typography

| role | font | em px | line px | tracking 1/64 px |
| --- | --- | --- | --- | --- |
| title | Inter | 23 | 28 | 0 |
| body | Inter | 17 | 20 | 0 |
| caption | Inter | 13 | 16 | 0 |
| code | JetBrains Mono | 17 | 20 | 0 |
| icon | Lucide | — | 20 | — |

## Spacing, shape and size

| token | px |
| --- | --- |
| `corner/kind` | 0 |
| `corner/set` | 15 |
| `decor/bar` | 0 |
| `decor/dots` | 0 |
| `decor/hatch` | 0 |
| `decor/lattice` | 0 |
| `decor/ticks` | 0 |
| `density/compact-control-height` | 32 |
| `density/compact-min-target` | 24 |
| `density/compact-row-height` | 36 |
| `m3-elevation/blur-0` | 0 |
| `m3-elevation/blur-1` | 2 |
| `m3-elevation/blur-2` | 6 |
| `m3-elevation/blur-3` | 8 |
| `m3-elevation/blur-4` | 12 |
| `m3-elevation/blur-5` | 16 |
| `m3-elevation/dialog-level` | 3 |
| `m3-elevation/flat-level` | 0 |
| `m3-elevation/level-0` | 0 |
| `m3-elevation/level-1` | 1 |
| `m3-elevation/level-2` | 3 |
| `m3-elevation/level-3` | 6 |
| `m3-elevation/level-4` | 8 |
| `m3-elevation/level-5` | 12 |
| `m3-elevation/lifted-level` | 3 |
| `m3-elevation/menu-level` | 2 |
| `m3-elevation/offset-0` | 0 |
| `m3-elevation/offset-1` | 1 |
| `m3-elevation/offset-2` | 2 |
| `m3-elevation/offset-3` | 4 |
| `m3-elevation/offset-4` | 6 |
| `m3-elevation/offset-5` | 8 |
| `m3-elevation/raised-level` | 1 |
| `m3-elevation/shadow-alpha` | 60 |
| `m3-elevation/toast-level` | 3 |
| `m3-size/button-padding` | 24 |
| `m3-size/checkbox` | 18 |
| `m3-size/checkbox-radius` | 2 |
| `m3-size/chip-height` | 32 |
| `m3-size/drawer` | 360 |
| `m3-size/field-height` | 56 |
| `m3-size/navigation-bar` | 80 |
| `m3-size/navigation-rail` | 80 |
| `m3-size/radio` | 20 |
| `m3-size/switch-height` | 32 |
| `m3-size/switch-thumb-off` | 16 |
| `m3-size/switch-thumb-on` | 24 |
| `m3-size/switch-thumb-pressed` | 28 |
| `m3-size/switch-width` | 52 |
| `m3-size/touch-target` | 48 |
| `radius/lg` | 28 |
| `radius/md` | 12 |
| `radius/sm` | 4 |
| `shape/extra-large` | 28 |
| `shape/extra-small` | 4 |
| `shape/full` | 4096 |
| `shape/large` | 16 |
| `shape/medium` | 12 |
| `shape/none` | 0 |
| `shape/small` | 8 |
| `size/border` | 1 |
| `size/control-height` | 40 |
| `size/elevation` | 0 |
| `size/indicator` | 18 |
| `size/track-height` | 4 |
| `space/lg` | 20 |
| `space/md` | 12 |
| `space/sm` | 6 |
| `space/xs` | 2 |
| `state/disabled-container` | 120 |
| `state/disabled-content` | 380 |
| `state/drag` | 160 |
| `state/focus` | 100 |
| `state/hover` | 80 |
| `state/press` | 100 |

In Comfortable density a control is at least 40 px tall (the smallest touch target). Compact density uses 32 px controls and 36 px rows, with padding reduced by 1 spacing step and a 24 px minimum for intrinsic interactive targets. Shadows: none.

Raised page cards resolve to flat with no elevation margin; floating panels keep their requested elevation style.

## Motion

fast 100 ms, normal 240 ms, slow 420 ms.

## Decoration

None: every widget is as the tokens say.

## Widgets

| widget | look |
| --- | --- |
| primary button, idle | `primary` fill, no outline, `on-primary` text, radius 4096 |
| primary button, hover | #c4aff4 fill, no outline, `on-primary` text, radius 4096 |
| primary button, pressed | #c1acf1 fill, no outline, `on-primary` text, radius 4096 |
| primary button, disabled | #2d2b31 fill, no outline, #646067 text, radius 4096 |
| secondary button, idle | #d0bcff fill, `border-strong` outline, `primary` text, radius 4096 |
| secondary button, hover | #d0bcff fill, `border-strong` outline, `primary` text, radius 4096 |
| secondary button, pressed | #d0bcff fill, `border-strong` outline, `primary` text, radius 4096 |
| secondary button, disabled | #2d2b31 fill, no outline, #646067 text, radius 4096 |
| ghost button, idle | #d0bcff fill, no outline, `primary` text, radius 4096 |
| ghost button, hover | #d0bcff fill, no outline, `primary` text, radius 4096 |
| ghost button, pressed | #d0bcff fill, no outline, `primary` text, radius 4096 |
| ghost button, disabled | #2d2b31 fill, no outline, #646067 text, radius 4096 |
| list item, chosen | #4a4458 fill, #e8def8 text |
| list item, idle | no fill, `text` text |
| list item, hover | #e6e0e9 fill, `text` text |
| list item, pressed | #e6e0e9 fill, `text` text |
| tab, chosen | no fill, `primary` text, `primary` bar under it |
| tab, idle | no fill, `text-muted` text |
| tab, hover | #cac4d0 fill, `text-muted` text |
| dialog | `surface-raised` fill, no outline, radius 28, soft shadow |
| menu | #211f26 fill, no outline, radius 4, soft shadow |
| toast | `text` fill, no outline, radius 4, soft shadow |

Source of the look: `crates/fusuma-ui/src/generated.rs` (no Material hooks yet), derived from `design/systems/material3.toml`.

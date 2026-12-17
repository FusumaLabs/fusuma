# Material 3 baseline design spec

Baseline colours from dodai; Inter and Fusuma sizes remain until M2. Roboto Medium is a later package. These colours have not been verified against m3.material.io.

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

| role | font | size |
| --- | --- | --- |
| title | Inter | 21 |
| body | Inter | 15 |
| caption | Inter | 11 |
| code | JetBrains Mono | 15 |
| icon | Lucide | 20 |

## Spacing, shape and size

| token | px |
| --- | --- |
| `corner/kind` | 0 |
| `corner/set` | 15 |
| `decor/bar` | 4 |
| `decor/dots` | 0 |
| `decor/hatch` | 0 |
| `decor/lattice` | 0 |
| `decor/ticks` | 0 |
| `density/compact-control-height` | 32 |
| `density/compact-min-target` | 24 |
| `density/compact-row-height` | 36 |
| `radius/lg` | 4 |
| `radius/md` | 3 |
| `radius/sm` | 2 |
| `size/border` | 1 |
| `size/control-height` | 44 |
| `size/elevation` | 0 |
| `size/indicator` | 20 |
| `size/track-height` | 6 |
| `space/lg` | 20 |
| `space/md` | 12 |
| `space/sm` | 6 |
| `space/xs` | 2 |

In Comfortable density a control is at least 44 px tall (the smallest touch target). Compact density uses 32 px controls and 36 px rows, with padding reduced by 1 spacing step and a 24 px minimum for intrinsic interactive targets. Shadows: none.

Raised page cards resolve to flat with no elevation margin; floating panels keep their requested elevation style.

## Motion

fast 100 ms, normal 240 ms, slow 420 ms.

## Decoration

| piece | rule | on a glass without greys |
| --- | --- | --- |
| seal bar | a `4` px bar in `primary` on the left edge of the chosen list row, inset a sixth of the height top and bottom | kept |

## Widgets

| widget | look |
| --- | --- |
| every widget | the tokens above, no hooks |

Source of the look: `crates/fusuma-ui/src/generated.rs` (no Material hooks yet), derived from `design/systems/material3.toml`.

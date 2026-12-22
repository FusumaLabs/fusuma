# Fusuma design spec

Named for the sliding paper door: sumi ink (dark) and washi paper (light), one vermilion accent, small corners, thin outlines; what floats sits on stacked sheets of paper (hard 1 px edges, no blur; a theme can ask for a blurred shadow instead), a bar on the chosen list row like a seal, an underline under the chosen tab.

Generated from `Theme` and `Palette` by `crates/fusuma-ui/tests/design.rs`; do not edit. The tokens are in `design/tokens/fusuma/`, the design file is built with `nu scripts/design.nu build`.

## Colour roles

| role | dark | light | contrast dark | contrast light |
| --- | --- | --- | --- | --- |
| `background` | `#14110f` | `#f4eee2` | 1.0 | 1.0 |
| `surface` | `#211c19` | `#fffaf1` | 1.1 | 1.1 |
| `surface-raised` | `#28221e` | `#eee6d7` | 1.2 | 1.1 |
| `border` | `#423a33` | `#d8cdb8` | 1.7 | 1.4 |
| `border-strong` | `#82766a` | `#887a64` | 4.3 | 3.6 |
| `text` | `#efe8dd` | `#2a2420` | 13.9 | 14.7 |
| `text-muted` | `#a89c8f` | `#685e54` | 6.3 | 6.1 |
| `text-disabled` | `#70675e` | `#a09688` | 3.0 | 2.8 |
| `primary` | `#ec5444` | `#c8372d` | 4.8 | 5.0 |
| `primary-hover` | `#f47060` | `#b02c24` | 6.6 | 5.6 |
| `primary-active` | `#e04c3c` | `#94221c` | 4.7 | 7.3 |
| `on-primary` | `#100c0a` | `#ffffff` | 5.5 | 5.2 |
| `danger` | `#ff6888` | `#a81440` | 6.1 | 7.1 |
| `success` | `#8abe68` | `#3a6c2c` | 7.7 | 6.0 |
| `warning` | `#e2b248` | `#845c08` | 8.6 | 5.7 |
| `info` | `#8296da` | `#344696` | 5.9 | 8.2 |

Contrast is the WCAG ratio of the colour against the surface it is read on (`on-primary` on `primary`, outlines and fills against the page).

## Typography

| role | font | em px | line px | tracking 1/64 px |
| --- | --- | --- | --- | --- |
| title | Inter | 17 | 20 | 0 |
| body | Inter | 12 | 15 | 0 |
| caption | Inter | 10 | 12 | 0 |
| code | JetBrains Mono | 12 | 15 | 0 |
| icon | Lucide | — | 20 | — |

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
| primary button, idle | `primary` fill, no outline, `on-primary` text, radius 2 |
| primary button, hover | `primary-hover` fill, no outline, `on-primary` text, radius 2 |
| primary button, pressed | `primary-active` fill, no outline, `on-primary` text, radius 2 |
| primary button, disabled | `surface` fill, no outline, `text-disabled` text, radius 2 |
| secondary button, idle | `surface` fill, no outline, `text` text, radius 2 |
| secondary button, hover | `surface-raised` fill, no outline, `text` text, radius 2 |
| secondary button, pressed | `border` fill, no outline, `text` text, radius 2 |
| secondary button, disabled | `surface` fill, no outline, `text-disabled` text, radius 2 |
| ghost button, idle | #28221e fill, no outline, `text` text, radius 2 |
| ghost button, hover | `surface-raised` fill, no outline, `text` text, radius 2 |
| ghost button, pressed | `border` fill, no outline, `text` text, radius 2 |
| ghost button, disabled | `surface` fill, no outline, `text-disabled` text, radius 2 |
| list item, chosen | `surface-raised` fill, `text` text |
| list item, idle | no fill, `text` text |
| list item, hover | `surface-raised` fill, `text` text |
| list item, pressed | `border` fill, `text` text |
| tab, chosen | no fill, `text` text, `primary` bar under it |
| tab, idle | no fill, `text-muted` text |
| tab, hover | `surface-raised` fill, `text` text |
| dialog | `surface` fill, `border-strong` outline, radius 3, no shadow |
| menu | `surface` fill, `border-strong` outline, radius 3, no shadow |
| toast | `surface-raised` fill, `primary` outline, radius 3, no shadow |

Source of the look: `crates/fusuma-ui/src/fusuma.rs`.

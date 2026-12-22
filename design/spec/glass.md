# Glass design spec

Frosted cards over an optional soft colour-blob scene, with directional edge light, a periwinkle accent, pill-shaped controls and large corners.

Generated from `Theme` and `Palette` by `crates/fusuma-ui/tests/design.rs`; do not edit. The tokens are in `design/tokens/glass/`, the design file is built with `nu scripts/design.nu build`.

## Colour roles

| role | dark | light | contrast dark | contrast light |
| --- | --- | --- | --- | --- |
| `background` | `#0d0b1f` | `#e8e9ff` | 1.0 | 1.0 |
| `surface` | `#1d1a45` | `#ffffff` | 1.2 | 1.2 |
| `surface-raised` | `#2c2866` | `#f1f1ff` | 1.5 | 1.1 |
| `border` | `#4a4690` | `#c5c6ea` | 2.4 | 1.4 |
| `border-strong` | `#8a86d6` | `#6d6fa8` | 6.0 | 3.9 |
| `text` | `#f2f1ff` | `#14142b` | 14.6 | 18.0 |
| `text-muted` | `#b4b1e0` | `#4c4d78` | 8.0 | 8.0 |
| `text-disabled` | `#6f6c9e` | `#9a9bc4` | 3.4 | 2.7 |
| `primary` | `#8080ff` | `#4a4ad8` | 5.0 | 6.4 |
| `primary-hover` | `#9a9aff` | `#3d3dc4` | 7.8 | 6.6 |
| `primary-active` | `#6a6af0` | `#3030a8` | 4.5 | 8.3 |
| `on-primary` | `#0b0b1a` | `#ffffff` | 6.0 | 6.4 |
| `danger` | `#ff6b8b` | `#c2214a` | 6.0 | 5.8 |
| `success` | `#5fe3a1` | `#12804a` | 10.1 | 5.0 |
| `warning` | `#ffcf5c` | `#8a6200` | 11.1 | 5.5 |
| `info` | `#6cb6ff` | `#1f5fb8` | 7.6 | 6.2 |

Contrast is the WCAG ratio of the colour against the surface it is read on (`on-primary` on `primary`, outlines and fills against the page).

## Typography

| role | font | em px | line px | tracking 1/64 px |
| --- | --- | --- | --- | --- |
| title | Inter | 18 | 22 | 0 |
| body | Inter | 12 | 15 | 0 |
| caption | Inter | 9 | 11 | 0 |
| code | JetBrains Mono | 12 | 15 | 0 |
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
| `radius/lg` | 24 |
| `radius/md` | 16 |
| `radius/sm` | 10 |
| `size/border` | 1 |
| `size/control-height` | 44 |
| `size/elevation` | 16 |
| `size/indicator` | 20 |
| `size/track-height` | 8 |
| `space/lg` | 24 |
| `space/md` | 14 |
| `space/sm` | 8 |
| `space/xs` | 4 |

In Comfortable density a control is at least 44 px tall (the smallest touch target). Compact density uses 32 px controls and 36 px rows, with padding reduced by 1 spacing step and a 24 px minimum for intrinsic interactive targets. Shadows: 16 px blur under floating panels.

## Motion

fast 120 ms, normal 260 ms, slow 450 ms.

## Decoration

Page cards blur the backdrop by 14 px and raise its saturation to 1400 thousandths, then apply the surface tint at 232 of 255 (floor 232); a 1 px directional edge at 90 of 255 and a faint inner glow finish the panel. The design suggests soft colour blobs, but the host opts in to the scene; a new tree has none. Where the backdrop cannot be processed the tint is nearly solid.

## Widgets

| widget | look |
| --- | --- |
| primary button, idle | `primary` fill, no outline, `on-primary` text, radius 22 |
| primary button, hover | `primary-hover` fill, no outline, `on-primary` text, radius 22 |
| primary button, pressed | `primary-active` fill, no outline, `on-primary` text, radius 22 |
| primary button, disabled | `surface` fill, `border` outline, `text-disabled` text, radius 22 |
| secondary button, idle | `surface` fill, `border` outline, `text` text, radius 22 |
| secondary button, hover | #2c2866 fill, `border` outline, `text` text, radius 22 |
| secondary button, pressed | `border` fill, `border` outline, `text` text, radius 22 |
| secondary button, disabled | `surface` fill, `border` outline, `text-disabled` text, radius 22 |
| ghost button, idle | #2c2866 fill, no outline, `text` text, radius 22 |
| ghost button, hover | `surface-raised` fill, no outline, `text` text, radius 22 |
| ghost button, pressed | #4a4690 fill, no outline, `text` text, radius 22 |
| ghost button, disabled | `surface` fill, `border` outline, `text-disabled` text, radius 22 |
| list item, chosen | #8080ff fill, `text` text |
| list item, idle | no fill, `text` text |
| list item, hover | `surface-raised` fill, `text` text |
| list item, pressed | #4a4690 fill, `text` text |
| tab, chosen | #8080ff fill, `text` text |
| tab, idle | no fill, `text-muted` text |
| tab, hover | `surface-raised` fill, `text` text |
| dialog | #2c2866 fill, `border` outline, radius 16, no shadow |
| menu | #2c2866 fill, `border` outline, radius 16, no shadow |
| toast | #2c2866 fill, `primary` outline, radius 16, no shadow |

Source of the look: `crates/fusuma-ui/src/glass.rs`.

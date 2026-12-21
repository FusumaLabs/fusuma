# fusuma-fonts

The font families Fusuma can bundle, for every renderer and every platform: sumie (desktop, web, phone) lays them
out with Parley and fills their outlines, and on a microcontroller from glyph atlases this
crate makes at build time. `no_std`, data only.

```toml
fusuma-fonts = "0.3"
```

```rust
use fusuma_fonts::{family, FontSet};

let fonts = FontSet::default_set();
let inter = family("inter"); // Some with the default preset, else None
assert_eq!(FontSet::NONE.sans, None);
```

**A family is one cargo feature, opt-in**, so nobody pays flash for a font they do not use. A sans brings Regular
and Bold, a mono one face. Runtime text additionally links Inter Medium and Semibold; other sans families use
real Regular for Medium and real Bold for Semibold. No synthetic bold is requested. Sizes are of the Latin subsets:

| Feature | Family | Role | Regular + Bold |
|---|---|---|---|
| `inter` (default) | Inter | sans | 61 + 62 KB; runtime adds 96,076 + 96,212 bytes |
| `roboto` | Roboto | sans | 62 + 62 KB |
| `atkinson-hyperlegible` | Atkinson Hyperlegible Next | sans | 35 + 35 KB |
| `ibm-plex-sans` | IBM Plex Sans | sans | 74 + 75 KB |
| `noto-sans` | Noto Sans | sans | 48 + 48 KB |
| `jetbrains-mono` (default) | JetBrains Mono | mono | 83 KB |
| `roboto-mono` | Roboto Mono | mono | 33 KB |
| `atkinson-hyperlegible-mono` | Atkinson Hyperlegible Mono | mono | 23 KB |
| `ibm-plex-mono` | IBM Plex Mono | mono | 52 KB |
| `noto-sans-mono` | Noto Sans Mono | mono | 36 KB |

**Presets** pair a sans with a mono; `preset-<id>` turns both on:

| Feature | Sans and mono |
|---|---|
| `preset-fusuma` (default) | Inter, JetBrains Mono |
| `preset-material` | Roboto, Roboto Mono: the Android and Material look |
| `preset-legible` | Atkinson Hyperlegible Next and Mono: for small screens and low vision |
| `preset-plex` | IBM Plex Sans and Mono |
| `preset-noto` | Noto Sans and Noto Sans Mono |
| `all-families` | every family |

**Which linked families draw is data**, the `[fonts]` table of the app's `fusuma.toml`:

```toml
[fonts]
preset = "legible"      # default: the first preset the build linked
sans = "roboto"         # or a family per role, over the preset's
mono = "roboto-mono"
sizes = [10, 15, 20]    # line heights of the glyph atlases, read at build time
```

`FontSet::choose` turns it into the set renderers draw with (`set_fonts` on each), and says what is wrong: a family
that is not linked names the feature that links it. With the `fusuma` facade: `fonts-fusuma` (default),
`fonts-material`, `fonts-legible`, `fonts-plex`, `fonts-noto`, `fonts-all`.

**Atlases** (feature `atlas`): every glyph of every linked face rasterised to 4-bit coverage at the line heights in
`[fonts] sizes` of the file `FUSUMA_SETTINGS` names (else 10, 15 and 20), about 40 KB a face. Atlas sizes
name line heights: their em is `line * 100 / 121` and their baseline follows the face's ascent. This discrete
embedded contract differs from runtime vector text, where size names the em and the line height defaults to 125%.
Sumie blends the atlas coverage and selects a strike no larger than the requested line (or the smallest).
Only regular and bold atlases are generated: Medium uses regular and Semibold uses bold. Bitmap text ignores
weight. Runtime and atlas pixels therefore intentionally differ for those roles. `fusuma-text` enables
`runtime-weights` transitively; a dependency graph without runtime text does not embed the two new font files.
Cargo feature unification can enable them if another dependency uses runtime text.

## The catalog

`fonts/catalog.toml` lists every family (role, where it comes from, its axes) and every preset; the cargo features
follow it (a test keeps the two in step). Each family's files are in `fonts/<id>/`: `regular.ttf`, `bold.ttf` (sans)
and its licence `OFL.txt`. `nu scripts/fonts.nu fetch` downloads a family, cuts static instances from a variable
font (fonttools), and subsets it to `COVERAGE`: ASCII, Latin-1, Latin Extended-A, the Romanian comma-below ș ț,
common punctuation and the euro sign. Not every family has the arrows; every one has the Latin and Romanian letters
(B612 was tried and left out: no ș, ț or ă). Greek, Cyrillic, CJK and emoji are not included. A family the catalog
names is checked at build time: its file must call itself by the catalog's name. Adding a family is a catalog entry,
a cargo feature and `fonts.nu fetch`.

The runtime Inter instances use the catalog's coverage, with `opsz=14`, `wght=500` and `wght=600`,
from the `cosmic-text` 0.15.0 distribution of Inter 4.1 variable (`Version 4.001;git-9221beed3`). The variable file has SHA-256
`4989b125924991b90d05b2d16e0e388c48f7d5bb8b30539bbf9c755278d0ccaf`; generation used HarfBuzz 15.0.0
`hb-subset` with `--unicodes` set to the catalog coverage, `--layout-features='*'` and
`--variations='opsz=14 wght=500'` (or `600`).
The font retains the upstream `Inter Variable` family name and `Regular` style name; selection uses its actual
OS/2 numeric weight. `scripts/fonts.nu fetch` regenerates the catalog's regular/bold files, not these two instances.
The two notices for the original static and variable distributions are included in Inter's `OFL.txt`.

## Licence

The code is MIT. Every family is under the **SIL Open Font License 1.1**, which allows bundling and redistribution
with software but requires the licence text to travel with the font: `Family::licence` is the text, and the files
are in `fonts/<id>/`. An application that ships a family should show it (an About screen or a notices file).

**Icons** are not here: they are [`fusuma-icons`](../fusuma-icons). **Kerning**: with the `atlas` feature each face carries the kerning pairs of the printable ASCII, and sumie applies them.

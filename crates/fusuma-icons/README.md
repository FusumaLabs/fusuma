# fusuma-icons

Every [Lucide](https://lucide.dev/icons/) icon (lucide-static 1.80.0, 2431 names) as one typed enum, `Icon`, offered four
ways: **typed**, as a **font**, as **SVG**, and as **Rust shapes**. `no_std`, no dependencies at its base.

```toml
fusuma-icons = "0.3"
```

No features are on by default; `svg`, `paths` and `paths-used` add the optional forms below.

```rust
use fusuma_icons::Icon;

let back = Icon::ArrowLeft;                            // a typo is a compile error
assert_eq!(back.name(), "arrow-left");                 // the name on lucide.dev
assert_eq!(Icon::from_name("arrow-left"), Some(back)); // for a name read from a file
let c: char = back.glyph();                            // its character in the font
assert_eq!(Icon::from_glyph(c), Some(back));
```

The variants are the lucide.dev names in PascalCase: `arrow-left` is `ArrowLeft`, `trash-2` is `Trash2`. (Lucide's
`arrow-down-0-1` and `arrow-down-01` are two icons; the first is `ArrowDown0_1`.) `Icon::ALL` lists them.

| Form | What | Cost |
|---|---|---|
| font | `FONT` (TrueType), `FONT_WOFF`, `FONT_WOFF2`: draw `icon.glyph()` as text in the family `FONT_FAMILY` | 1 MB, 450 KB, 320 KB, linked only where used |
| SVG | feature `svg`: `Icon::svg()` (a whole document, displays as text) and `Icon::svg_body()` | 450 KB of text |
| Rust | feature `paths`: `Icon::shapes()` for every icon, cubic Bézier paths in 1/64 of the 24-unit grid; `paths-used`: only the icons the toolkit draws and `[icons] used` names | 360 KB, or a few KB |

```rust,ignore
for shape in Icon::House.shapes().unwrap() {        // features `paths`
    for cmd in shape {                              // Move, Line, Cubic, Close
        // stroke it STROKE (2 grid units) wide, round caps and joins; fill it too when `shape.filled`
    }
}
println!("{}", Icon::House.svg());                  // feature `svg`
```

**Filled.** Lucide draws outlines only. `icon.glyph_filled()` is a character (the font has none like it) that asks a renderer
for the icon filled: its closed shapes (`shape.is_closed()`) are filled in, and what lies inside them (`Shapes::parts()`:
`Part::Solid`, `Part::Detail`) is cut out in the colour behind it, which a Fusuma widget knows (`TextStyle::knockout`). A
shape with nothing closed (an arrow) is unchanged.

In Fusuma, widgets take an `Icon` (`button("Save").icon(Icon::Save)`, `tab(..).icon(..)`, `fusuma::icon(Icon::Bell)`) and the
renderers draw it from its shapes: **sumie** on a desktop, a phone or the web, every icon, kept as a mask once drawn; **the
same on a microcontroller** from the shapes too, at any size, with round joins and caps (`icons` for the toolkit's own and `[icons] used` in the `fusuma.toml` that
`FUSUMA_SETTINGS` names, which stops the build on a name Lucide does not have; `icons-all` for every icon). A text screen
has no icon font: every icon is one stand-in character.

**Updating.** `nu scripts/icons.nu fetch [--version <v>]` downloads the package and writes `src/names.rs`, `data/svg.txt`
and the fonts, all committed, so a build needs no network. The build turns `data/svg.txt` into the shapes: `path` with every
command (arcs become quarter-turn cubics), `circle`, `ellipse`, `rect`, `line`, `polyline`, `polygon`.

## Licence

The code is MIT. The Lucide icons and font are ISC, with parts MIT from Feather: the text is `fonts/LICENSE-lucide.txt`, and
`LICENCE` is the same text in the code. An application that ships them should show it.

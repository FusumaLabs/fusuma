# fusuma-avatars

Avatars from any seed: the same name always gives the same face. Pixel robots, creatures, identicons, circuit glyphs and
orbits, at 8, 16 or 32 cells a side, in a palette made from the seed or one you give. `no_std`, no dependencies at its base, and it
knows nothing about what the avatars are for.

```toml
fusuma-avatars = "0.3"
```

No features are on by default. `alloc` adds owned RGBA and SVG output; `render` adds Fusuma image output.

```rust
use fusuma_avatars::{Avatar, Config, Mood, Resolution, Style};

let config = Config::new()
    .style(Style::Robot)
    .resolution(Resolution::Bit16)
    .mood(Mood::Happy)
    .family("team-blue"); // siblings share a shape and a hue
let avatar = Avatar::new("agent-42", &config);
let [r, g, b, a] = avatar.rgba(3, 4);
```

- **Style:** `Robot`, `Creature`, `Identicon`, `Glyph`, `Orbit`, or `Any` (the seed picks).
- **Resolution:** `Bit8` (a few bold shapes), `Bit16` (expression, rim light, shading), `Bit32` (pupils, dithering, more traces).
- **Colour:** `Tone` (`Neon`, `Pastel`, `Muted`, `Mono`), `hue_range`, or a whole `Palette`; `background`, `outline`.
- **Mood:** `Neutral`, `Happy`, `Busy`, `Alert`, `Sleepy`, `Off`: the same avatar with another face.
- **Family:** the same family means the same style, shape and (nearly) hue; the seed makes each one its own.
- **Asymmetry:** 0 is a mirror, up to 100 scrambles the right half.

Output: `role(x, y)` and `rgba(x, y)` per cell, `write_rgba(scale, &mut buf)`, with the `alloc` feature `to_rgba` and `to_svg`,
with the `render` feature `image` (a Fusuma `Image`). In Fusuma it comes as `fusuma::avatars` with the `avatars` feature.

## Licence

MIT.

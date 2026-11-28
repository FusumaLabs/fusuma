#![doc = include_str!("../README.md")]
#![no_std]

mod names;
mod shapes;

use core::fmt;

pub use names::{COUNT, Icon};
pub use shapes::{Cmd, GRID, Part, Pt, STROKE, Shape, Shapes, UNIT};

/// The Lucide font as TrueType, every icon of it (about 1 MB, linked only where it is used).
pub const FONT: &[u8] = include_bytes!("../fonts/lucide.ttf");

/// The same font as WOFF, for a web page (about 450 KB).
pub const FONT_WOFF: &[u8] = include_bytes!("../fonts/lucide.woff");

/// The same font as WOFF2, for a web page (about 320 KB).
pub const FONT_WOFF2: &[u8] = include_bytes!("../fonts/lucide.woff2");

/// The family name the font calls itself, which is what a text layout asks for.
pub const FONT_FAMILY: &str = "lucide";

/// The licence text of the Lucide font (ISC, with parts MIT from Feather): ship it with any binary that bundles it.
pub const LICENCE: &str = include_str!("../fonts/LICENSE-lucide.txt");

/// The lucide-static version the font and the names are from.
pub const VERSION: &str = "1.80.0";

/// Added to an icon's character to ask for it filled (a character of Unicode's private plane 15, which the font does not
/// have): see [`Icon::glyph_filled`].
pub const FILLED: u32 = 0xF_0000;

impl Icon {
    /// The character of the icon in [`FONT`]: drawn as text in that font, it is the icon.
    #[must_use]
    pub fn glyph(self) -> char {
        names::GLYPHS[self as usize]
    }

    /// The name on lucide.dev (`"arrow-left"`).
    #[must_use]
    pub fn name(self) -> &'static str {
        names::NAMES[self as usize]
    }

    /// The character that asks for the icon filled: [`glyph`](Self::glyph) plus [`FILLED`]. The font has no such
    /// character; a renderer that knows it fills the closed shapes of the icon as well as stroking it.
    #[must_use]
    pub fn glyph_filled(self) -> char {
        let g = self.glyph();
        char::from_u32(u32::from(g) + FILLED).unwrap_or(g)
    }

    /// The character of the icon, filled or not, in [`FONT`] terms: `c` with the fill request taken off.
    #[must_use]
    pub fn unfilled_glyph(c: char) -> char {
        if Self::is_filled_glyph(c) {
            char::from_u32(u32::from(c) - FILLED).unwrap_or(c)
        } else {
            c
        }
    }

    /// Whether `c` is a [`glyph_filled`](Self::glyph_filled) character.
    #[must_use]
    pub fn is_filled_glyph(c: char) -> bool {
        (FILLED..FILLED + 0x1_0000).contains(&u32::from(c))
    }

    /// The icon whose character in [`FONT`] is `c`, when there is one; a [`glyph_filled`](Self::glyph_filled) character
    /// gives its icon too. An alias shares its character with its icon: the first of them, in name order, is the one found.
    #[must_use]
    pub fn from_glyph(c: char) -> Option<Self> {
        let c = Self::unfilled_glyph(c);
        let at = names::BY_GLYPH.partition_point(|&(g, _)| g < c);
        match names::BY_GLYPH.get(at) {
            Some(&(g, i)) if g == c => Some(Self::ALL[usize::from(i)]),
            _ => None,
        }
    }

    /// The icon called `name` on lucide.dev (`"arrow-left"`), for a name read from a file; `None` when Lucide has no
    /// such icon. In code, use the variant (`Icon::ArrowLeft`), which the compiler checks.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        names::NAMES.binary_search(&name).ok().map(|i| Self::ALL[i])
    }
}

/// The SVG of an icon (feature `svg`): `Icon::House.svg()` displays as a whole document, 24 by 24, in `currentColor`.
#[cfg(feature = "svg")]
mod svg {
    use core::fmt;

    use super::Icon;

    include!(concat!(env!("OUT_DIR"), "/svg_index.rs"));

    const TEXT: &str = include_str!("../data/svg.txt");

    impl Icon {
        /// The elements inside the icon's `<svg>`: `<path d="M19 12H5"/>` and the like, to put in an SVG of your own.
        #[must_use]
        pub fn svg_body(self) -> &'static str {
            let (a, b) = SVG[self as usize];
            &TEXT[a as usize..b as usize]
        }

        /// The icon as an SVG document (the one lucide.dev gives): 24 by 24 units, drawn with the current colour, 2
        /// units wide, round caps and joins. Displays as text, so `to_string()` or `write!` it.
        #[must_use]
        pub const fn svg(self) -> Svg {
            Svg(self)
        }
    }

    /// An icon's SVG document; see [`Icon::svg`].
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Svg(Icon);

    impl fmt::Display for Svg {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(
                f,
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"24\" height=\"24\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\">{}</svg>",
                self.0.svg_body()
            )
        }
    }
}

#[cfg(feature = "svg")]
pub use svg::Svg;

/// The shapes of the icons (features `paths`, every icon, and `paths-used`, the toolkit's and the app's own).
#[cfg(any(feature = "paths", feature = "paths-used"))]
mod paths {
    include!(concat!(env!("OUT_DIR"), "/paths.rs"));

    use super::{Icon, Shapes};

    impl Icon {
        /// The icon's shapes, to draw as strokes (`STROKE` wide, round caps and joins). `None` when this build has no
        /// shapes for the icon: with `paths-used` only the icons the toolkit and `[icons] used` name have them.
        #[must_use]
        pub fn shapes(self) -> Option<Shapes<'static>> {
            let i = self as u16;
            let at = INDEX.binary_search_by_key(&i, |&(i, ..)| i).ok()?;
            let (_, a, b) = INDEX[at];
            Some(Shapes::new(&DATA[a as usize..b as usize]))
        }
    }
}

impl fmt::Display for Icon {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    #[test]
    fn what_a_shape_is_when_filled_follows_what_lies_inside_it() {
        use crate::Part;
        // A circle with two lines inside: the circle is solid with holes, the lines are details of it.
        let parts: std::vec::Vec<Part> = Icon::Info
            .shapes()
            .unwrap()
            .parts()
            .map(|(_, p)| p)
            .collect();
        assert!(parts.contains(&Part::Solid { holes: true }));
        assert!(parts.contains(&Part::Detail));
        // A plain arrow has nothing to fill.
        assert!(
            Icon::ArrowRight
                .shapes()
                .unwrap()
                .parts()
                .all(|(_, p)| p == Part::Outline)
        );
    }

    #[test]
    fn a_filled_glyph_is_the_same_icon_asked_to_be_filled() {
        for icon in Icon::ALL {
            let f = icon.glyph_filled();
            assert!(Icon::is_filled_glyph(f) && !Icon::is_filled_glyph(icon.glyph()));
            assert_eq!(Icon::unfilled_glyph(f), icon.glyph());
            assert_eq!(Icon::from_glyph(f), Icon::from_glyph(icon.glyph()));
        }
    }

    #[test]
    fn the_names_are_sorted_and_every_icon_finds_itself_by_its_name() {
        for pair in names::NAMES.windows(2) {
            assert!(pair[0] < pair[1], "{} before {}", pair[0], pair[1]);
        }
        assert_eq!(Icon::ALL.len(), COUNT);
        for (i, icon) in Icon::ALL.into_iter().enumerate() {
            assert_eq!(icon as usize, i, "{icon}");
            assert_eq!(Icon::from_name(icon.name()), Some(icon), "{icon}");
        }
    }

    #[test]
    fn an_icon_is_a_variant_with_a_name_and_a_character() {
        assert_eq!(Icon::House.name(), "house");
        assert_eq!(Icon::ArrowLeft.name(), "arrow-left");
        assert_eq!(Icon::from_name("arrow-left"), Some(Icon::ArrowLeft));
        assert_eq!(Icon::from_name("not-an-icon"), None);
        assert_ne!(Icon::House.glyph(), Icon::Settings.glyph());
        assert_eq!(std::format!("{}", Icon::ArrowDown0_1), "arrow-down-0-1");
    }

    #[test]
    fn every_character_is_in_the_private_use_area_and_in_the_font() {
        let has = ttf_cmap(FONT);
        for icon in Icon::ALL {
            let c = icon.glyph();
            assert!(('\u{e000}'..='\u{f8ff}').contains(&c), "{icon}");
            assert!(has(c), "{icon} is not in the font");
        }
    }

    #[test]
    fn a_character_finds_its_icon_and_the_font_has_three_formats() {
        for icon in Icon::ALL {
            let found = Icon::from_glyph(icon.glyph()).unwrap();
            assert_eq!(found.glyph(), icon.glyph(), "{icon}");
            assert!(found <= icon, "{icon}: the first alias is found");
        }
        assert_eq!(Icon::from_glyph('a'), None);
        assert_eq!(&FONT[..4], &[0, 1, 0, 0]);
        assert_eq!(&FONT_WOFF[..4], b"wOFF");
        assert_eq!(&FONT_WOFF2[..4], b"wOF2");
    }

    #[cfg(feature = "svg")]
    #[test]
    fn every_icon_is_an_svg() {
        let text = include_str!("../data/svg.txt");
        assert_eq!(text.lines().count(), COUNT);
        for (icon, line) in Icon::ALL.into_iter().zip(text.lines()) {
            let (name, body) = line.split_once('\t').unwrap();
            assert_eq!(name, icon.name());
            assert_eq!(icon.svg_body(), body, "{icon}");
            assert!(body.starts_with('<') && body.ends_with("/>"), "{icon}");
        }
        let doc = std::format!("{}", Icon::ArrowLeft.svg());
        assert!(doc.starts_with("<svg ") && doc.ends_with("</svg>"));
        assert!(doc.contains(r#"<path d="M19 12H5"/>"#));
    }

    #[cfg(feature = "paths")]
    #[test]
    fn every_icon_has_shapes_inside_the_grid() {
        for icon in Icon::ALL {
            let shapes: std::vec::Vec<_> =
                icon.shapes().unwrap_or_else(|| panic!("{icon}")).collect();
            assert!(!shapes.is_empty(), "{icon}");
            for shape in shapes {
                let cmds: std::vec::Vec<_> = shape.collect();
                assert!(matches!(cmds[0], Cmd::Move(_)), "{icon} starts with a move");
                let inside = |p: Pt| {
                    (-GRID / 4..=GRID + GRID / 4).contains(&p.x)
                        && (-GRID / 4..=GRID + GRID / 4).contains(&p.y)
                };
                for c in cmds {
                    match c {
                        Cmd::Move(p) | Cmd::Line(p) => assert!(inside(p), "{icon}: {p:?}"),
                        Cmd::Cubic(a, b, c) => {
                            assert!(inside(a) && inside(b) && inside(c), "{icon}")
                        }
                        Cmd::Close => {}
                    }
                }
            }
        }
    }

    #[cfg(feature = "paths")]
    #[test]
    fn the_shapes_are_what_the_svg_says() {
        // `arrow-left`: `m12 19-7-7 7-7` and `M19 12H5`.
        let shapes: std::vec::Vec<std::vec::Vec<Cmd>> = Icon::ArrowLeft
            .shapes()
            .unwrap()
            .map(Iterator::collect)
            .collect();
        let p = |x: i16, y: i16| Pt {
            x: x * UNIT,
            y: y * UNIT,
        };
        assert_eq!(shapes.len(), 2);
        assert_eq!(
            shapes[0],
            [
                Cmd::Move(p(12, 19)),
                Cmd::Line(p(5, 12)),
                Cmd::Line(p(12, 5))
            ]
        );
        assert_eq!(shapes[1], [Cmd::Move(p(19, 12)), Cmd::Line(p(5, 12))]);
        // A circle is four cubics and a close; `circle`'s is `r = 10` at the centre, and `ellipsis` has dots filled.
        let circle: std::vec::Vec<Cmd> = Icon::Circle.shapes().unwrap().next().unwrap().collect();
        assert_eq!(circle.len(), 6);
        assert_eq!(circle[0], Cmd::Move(p(22, 12)));
        assert!(Icon::Pointer.shapes().is_some());
    }

    #[cfg(all(feature = "paths", feature = "svg"))]
    #[test]
    fn every_element_of_the_svg_is_a_shape() {
        for icon in Icon::ALL {
            let elements = icon.svg_body().matches("/>").count();
            assert_eq!(icon.shapes().unwrap().count(), elements, "{icon}");
        }
    }

    /// A check that the font has a glyph for a character, from its `cmap` (format 12 groups), with no dependency.
    fn ttf_cmap(data: &'static [u8]) -> impl Fn(char) -> bool {
        let u16_at = move |o: usize| u32::from(u16::from_be_bytes([data[o], data[o + 1]]));
        let u32_at =
            move |o: usize| u32::from_be_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]]);
        let tables = u16_at(4) as usize;
        let cmap = (0..tables)
            .map(|i| 12 + i * 16)
            .find(|&r| &data[r..r + 4] == b"cmap")
            .map(|r| u32_at(r + 8) as usize)
            .expect("a cmap table");
        let subs = u16_at(cmap + 2) as usize;
        let ranges: std::vec::Vec<(u32, u32)> = (0..subs)
            .map(|i| cmap + u32_at(cmap + 4 + i * 8 + 4) as usize)
            .filter(|&s| u16_at(s) == 12)
            .flat_map(|s| {
                let groups = u32_at(s + 12) as usize;
                (0..groups).map(move |g| {
                    let o = s + 16 + g * 12;
                    (u32_at(o), u32_at(o + 4))
                })
            })
            .collect();
        move |c| ranges.iter().any(|&(a, b)| (a..=b).contains(&(c as u32)))
    }
}

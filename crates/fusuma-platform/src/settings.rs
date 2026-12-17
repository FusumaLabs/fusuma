//! Reading a settings file (`fusuma.toml`).
//!
//! ```toml
//! [render]
//! pixels = "auto"      # auto (the default), rgb565 or rgba8
//! fallback = true       # step down to a lighter pixel format if the chosen one does not fit; default true
//! min_free_kb = 100     # internal RAM that must stay free after the frame; default 100 (a guess)
//!
//! [fonts]
//! preset = "material"   # a preset of fusuma-fonts' catalog; default: the first one the build linked
//! sans = "roboto"       # or name the families one by one, overriding the preset's
//! mono = "roboto-mono"
//! sizes = [10, 15, 20]  # line heights of the glyph atlases (sumie without run-time text), read at build time
//!
//! [icons]
//! used = ["house", "settings"]  # Lucide icons (lucide.dev names) sumie has the shapes of, besides the toolkit's own; read at build time
//!
//! [theme]
//! palette = "forest"    # fusuma (default), forest, ocean, petrol or violet; the app can switch at run time
//! accent = "violet"     # another palette's main-action colour on it
//! density = "compact"   # comfortable or compact; host default when omitted
//!
//! [cells]               # a text UI's look (a terminal, a serial console, a character panel)
//! preset = "ascii"      # unicode (the default), ascii or mono (unicode, no colour)
//! glyphs = { check_on = "[X]", bar_full = "=" }       # any glyph by name, over the preset's
//! emphasis = { hover = ["underline"], focus = ["bold", "reverse"] }   # attributes a state adds
//! ```
//!
//! Every key is optional, and a key left out says nothing, so the layer below it decides. An unknown key
//! or pixels name is an error that names it. [`SETTINGS_SCHEMA`] is the JSON schema of a settings file.

use serde::Deserialize;

use crate::{FormatSetting, PixelFormat, RenderLayer};

/// The JSON schema of a settings file, for editors and for a wizard to validate against.
pub const SETTINGS_SCHEMA: &str = include_str!("../fusuma.schema.json");

/// Why settings could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsError(pub std::string::String);

impl core::fmt::Display for SettingsError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SettingsError {}

/// The `[render]` table as written. Another crate whose file has a `[render]` table of its own (a board
/// file) embeds this as the field's type and turns it into a layer with [`into_layer`](Self::into_layer).
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RawRender {
    /// `pixels`.
    pub pixels: Option<std::string::String>,
    /// `fallback`.
    pub fallback: Option<bool>,
    /// `min_free_kb`.
    pub min_free_kb: Option<u32>,
}

impl RawRender {
    /// The layer these settings make.
    ///
    /// # Errors
    /// [`SettingsError`] for a pixel format name that is not `auto` or one of [`PixelFormat::ALL`].
    pub fn into_layer(self) -> Result<RenderLayer, SettingsError> {
        let pixels = match self.pixels.as_deref() {
            None => None,
            Some("auto") => Some(FormatSetting::Auto),
            Some(name) => Some(FormatSetting::Fixed(
                PixelFormat::from_name(name).ok_or_else(|| {
                    let known: std::vec::Vec<&str> =
                        PixelFormat::ALL.iter().map(|b| b.name()).collect();
                    SettingsError(std::format!(
                        "unknown pixel format '{name}'; known: auto, {}",
                        known.join(", ")
                    ))
                })?,
            )),
        };
        Ok(RenderLayer {
            pixels,
            fallback: self.fallback,
            min_free_kb: self.min_free_kb,
        })
    }
}

/// The `[fonts]` table: which of the linked font families draw. The names are checked against the families the
/// build linked by the platform that applies them (`fusuma::fonts::FontSet::choose`); this crate knows no fonts.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct FontChoice {
    /// A preset's id (`material`).
    pub preset: Option<std::string::String>,
    /// The sans family's id, over the preset's.
    pub sans: Option<std::string::String>,
    /// The mono family's id, over the preset's.
    pub mono: Option<std::string::String>,
    /// Line heights the glyph atlases are made at. Read at build time (`fusuma-fonts` reads the file
    /// `FUSUMA_SETTINGS` names); at run time only compared with what the build made.
    pub sizes: Option<std::vec::Vec<u16>>,
}

/// The `[theme]` table: which palette and accent the app starts with. Names are checked by the platform against
/// `fusuma::Palette::named` and `fusuma::Accent::named`; this crate knows no colours.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ThemeChoice {
    /// A palette's name (`forest`).
    pub palette: Option<std::string::String>,
    /// An accent's name (`violet`), put on the palette.
    pub accent: Option<std::string::String>,
    /// A control density: `comfortable` or `compact`.
    pub density: Option<std::string::String>,
}

/// The `[cells]` table: how a text UI looks. Names are checked by the platform against `fusuma::CellTheme`
/// (`CellTheme::choose`, `set_glyph`, `set_emphasis`); this crate knows no glyphs.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CellsChoice {
    /// A preset's name (`ascii`).
    pub preset: Option<std::string::String>,
    /// Glyphs by name, over the preset's: a text for a box or a switch, a single character for the rest.
    pub glyphs: Option<std::collections::BTreeMap<std::string::String, std::string::String>>,
    /// The attributes a state adds, by state: `bold`, `dim`, `italic`, `underline`, `reverse`.
    pub emphasis:
        Option<std::collections::BTreeMap<std::string::String, std::vec::Vec<std::string::String>>>,
}

/// The `[icons]` table: which Lucide icons sumie has the shapes of, besides the toolkit's own. Read at
/// build time (`fusuma-icons` reads the file `FUSUMA_SETTINGS` names, and stops the build on a name Lucide does not
/// have); a renderer that draws from the font needs none.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct IconChoice {
    /// The names on lucide.dev (`arrow-left`), the ones the app draws.
    pub used: Option<std::vec::Vec<std::string::String>>,
}

/// A settings file (`fusuma.toml`), read and checked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// The `[render]` table as a layer (empty when the file has none).
    pub render: RenderLayer,
    /// The `[fonts]` table (all `None` when the file has none).
    pub fonts: FontChoice,
    /// The `[icons]` table (all `None` when the file has none).
    pub icons: IconChoice,
    /// The `[theme]` table (all `None` when the file has none).
    pub theme: ThemeChoice,
    /// The `[cells]` table (all `None` when the file has none).
    pub cells: CellsChoice,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    render: Option<RawRender>,
    fonts: Option<FontChoice>,
    icons: Option<IconChoice>,
    theme: Option<ThemeChoice>,
    cells: Option<CellsChoice>,
}

impl Settings {
    /// Reads a settings file. A table or key it does not know is an error, so a typo is not silence.
    ///
    /// # Errors
    /// [`SettingsError`] for text that is not valid TOML, an unknown key or table, an unknown pixel format, or a line
    /// height outside 6 to 96.
    pub fn from_toml(text: &str) -> Result<Self, SettingsError> {
        let file: File = toml::from_str(text)
            .map_err(|e| SettingsError(std::string::ToString::to_string(&e)))?;
        let fonts = file.fonts.unwrap_or_default();
        if let Some(bad) = fonts
            .sizes
            .iter()
            .flatten()
            .find(|s| !(6..=96).contains(*s))
        {
            return Err(SettingsError(std::format!(
                "fonts.sizes: {bad} is not a line height of 6 to 96"
            )));
        }
        let theme = file.theme.unwrap_or_default();
        if let Some(name) = theme.density.as_deref()
            && !matches!(name, "comfortable" | "compact")
        {
            return Err(SettingsError(std::format!(
                "unknown density '{name}'; known: comfortable, compact"
            )));
        }
        Ok(Self {
            render: file
                .render
                .map_or(Ok(RenderLayer::EMPTY), RawRender::into_layer)?,
            fonts,
            icons: file.icons.unwrap_or_default(),
            theme,
            cells: file.cells.unwrap_or_default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Render;

    #[test]
    fn a_full_table_is_read() {
        let l = Settings::from_toml(
            "[render]\npixels = \"rgba8\"\nfallback = false\nmin_free_kb = 64\n",
        )
        .unwrap()
        .render;
        assert_eq!(l.pixels, Some(FormatSetting::Fixed(PixelFormat::Rgba8)));
        assert_eq!((l.fallback, l.min_free_kb), (Some(false), Some(64)));
    }

    #[test]
    fn what_is_left_out_says_nothing() {
        assert_eq!(Settings::from_toml("").unwrap().render, RenderLayer::EMPTY);
        assert_eq!(
            Settings::from_toml("[render]\n").unwrap().render,
            RenderLayer::EMPTY
        );
        let l = Settings::from_toml("[render]\nfallback = false\n")
            .unwrap()
            .render;
        assert_eq!(l.pixels, None);
        assert_eq!(
            Render::layered(&[l]).min_free_kb,
            crate::DEFAULT_MIN_FREE_KB
        );
    }

    #[test]
    fn auto_is_written_out_and_every_format_name_works() {
        let auto = Settings::from_toml("[render]\npixels = \"auto\"\n")
            .unwrap()
            .render;
        assert_eq!(auto.pixels, Some(FormatSetting::Auto));
        for b in PixelFormat::ALL {
            let l = Settings::from_toml(&std::format!("[render]\npixels = \"{}\"\n", b.name()))
                .unwrap()
                .render;
            assert_eq!(l.pixels, Some(FormatSetting::Fixed(b)));
        }
    }

    #[test]
    fn the_fonts_table_is_read_and_checked() {
        let s = Settings::from_toml(
            "[fonts]\npreset = \"material\"\nmono = \"jetbrains-mono\"\nsizes = [12, 18]\n",
        )
        .unwrap();
        assert_eq!(
            s.fonts,
            FontChoice {
                preset: Some("material".into()),
                sans: None,
                mono: Some("jetbrains-mono".into()),
                sizes: Some(std::vec![12, 18]),
            }
        );
        assert_eq!(s.render, RenderLayer::EMPTY);
        assert_eq!(
            Settings::from_toml("").unwrap().fonts,
            FontChoice::default()
        );
        let err = |t: &str| Settings::from_toml(t).unwrap_err().to_string();
        assert!(err("[fonts]\nsizes = [4]\n").contains("fonts.sizes: 4"));
        assert!(err("[fonts]\nfamily = \"x\"\n").contains("family"));
        assert!(err("[font]\npreset = \"x\"\n").contains("font"));
        for key in ["preset", "sans", "mono", "sizes"] {
            assert!(
                SETTINGS_SCHEMA.contains(&std::format!("\"{key}\"")),
                "the schema has fonts.{key}"
            );
        }
    }

    #[test]
    fn the_theme_table_is_read() {
        let s =
            Settings::from_toml("[theme]\npalette = \"forest\"\naccent = \"violet\"\n").unwrap();
        assert_eq!(
            s.theme,
            ThemeChoice {
                palette: Some("forest".into()),
                accent: Some("violet".into()),
                density: None,
            }
        );
        assert_eq!(
            Settings::from_toml("").unwrap().theme,
            ThemeChoice::default()
        );
        let e = Settings::from_toml("[theme]\ncolour = \"red\"\n")
            .unwrap_err()
            .to_string();
        assert!(e.contains("colour"), "{e}");
        for name in ["comfortable", "compact"] {
            let s = Settings::from_toml(&std::format!("[theme]\ndensity = \"{name}\"")).unwrap();
            assert_eq!(s.theme.density.as_deref(), Some(name));
        }
        let e = Settings::from_toml("[theme]\ndensity = \"comapct\"")
            .unwrap_err()
            .to_string();
        assert!(e.contains("unknown density 'comapct'"), "{e}");
        for key in ["\"theme\"", "\"palette\"", "\"accent\"", "\"density\""] {
            assert!(SETTINGS_SCHEMA.contains(key), "the schema has {key}");
        }
    }

    #[test]
    fn the_cells_table_is_read() {
        let s = Settings::from_toml(
            "[cells]\npreset = \"ascii\"\nglyphs = { check_on = \"[X]\" }\nemphasis = { hover = [\"underline\"] }\n",
        )
        .unwrap();
        assert_eq!(s.cells.preset.as_deref(), Some("ascii"));
        assert_eq!(s.cells.glyphs.as_ref().unwrap()["check_on"], "[X]");
        assert_eq!(s.cells.emphasis.as_ref().unwrap()["hover"], ["underline"]);
        assert_eq!(
            Settings::from_toml("").unwrap().cells,
            CellsChoice::default()
        );
        let e = Settings::from_toml("[cells]\nglyph = {}\n")
            .unwrap_err()
            .to_string();
        assert!(e.contains("glyph"), "{e}");
        for key in ["\"cells\"", "\"preset\"", "\"glyphs\"", "\"emphasis\""] {
            assert!(SETTINGS_SCHEMA.contains(key), "the schema has {key}");
        }
    }

    #[test]
    fn mistakes_are_errors_that_name_the_problem() {
        let err = |t: &str| Settings::from_toml(t).unwrap_err().to_string();
        assert!(err("[render]\npixels = \"vello\"\n").contains("unknown pixel format 'vello'"));
        assert!(err("[render]\npixels = \"vello\"\n").contains("auto, "));
        assert!(err("[render]\nbogus = 1\n").contains("bogus"));
        assert!(
            err("[rendr]\npixels = \"rgb565\"\n").contains("rendr"),
            "a typo in the table name"
        );
        assert!(
            err("[render]\nfallback = \"yes\"\n").contains("fallback")
                || err("[render]\nfallback = \"yes\"\n").contains("bool")
        );
        assert!(
            err("[render]\nmin_free_kb = -1\n").contains("min_free_kb")
                || err("[render]\nmin_free_kb = -1\n").contains("u32")
        );
        assert!(!err("[render\n").is_empty(), "broken TOML");
    }

    #[test]
    fn the_schema_names_exactly_the_keys_and_formats_the_parser_takes() {
        let v: serde_json_free::Names = serde_json_free::names(SETTINGS_SCHEMA);
        for key in [
            "pixels",
            "fallback",
            "min_free_kb",
            "density",
            "comfortable",
            "compact",
        ] {
            assert!(v.has(key), "the schema lacks {key}");
        }
        for b in PixelFormat::ALL {
            assert!(v.has(b.name()), "the schema lacks {}", b.name());
        }
        assert!(v.has("auto") && v.has("additionalProperties"));
        assert!(!v.has("ram_share_percent"));
    }

    /// Just enough to ask whether a quoted word appears in the schema, without a JSON dependency.
    mod serde_json_free {
        pub struct Names(std::string::String);
        pub fn names(s: &str) -> Names {
            Names(s.to_owned())
        }
        impl Names {
            pub fn has(&self, word: &str) -> bool {
                self.0.contains(&std::format!("\"{word}\""))
            }
        }
    }
}

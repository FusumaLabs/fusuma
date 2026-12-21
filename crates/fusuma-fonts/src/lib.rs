#![doc = include_str!("../README.md")]
#![no_std]

/// Glyph atlases of the enabled fonts (feature `atlas`).
#[cfg(feature = "atlas")]
pub mod atlas;

/// One bundled font file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FontFile {
    /// The family name inside the file, which is what a layout asks for.
    pub family: &'static str,
    /// Whether this is the bold face of the family.
    pub bold: bool,
    /// Numeric OpenType weight of this actual file, not a request for synthetic bold.
    pub weight: u16,
    /// The TrueType data.
    pub data: &'static [u8],
}

/// What a family is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Running text and titles; comes with a bold face.
    Sans,
    /// Fixed-width text (code, logs, numbers in columns).
    Mono,
}

/// A family the build linked: its files and licence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Family {
    /// The id the catalog, the cargo feature and the settings use (`"roboto"`).
    pub id: &'static str,
    /// The catalog family name (`"Roboto"`); individual files can have a different internal family.
    pub name: &'static str,
    /// What it is for.
    pub role: Role,
    /// One line about it.
    pub about: &'static str,
    /// The regular face.
    pub regular: FontFile,
    /// The medium face, when bundled for runtime shaping.
    pub medium: Option<FontFile>,
    /// The semibold face, when bundled for runtime shaping.
    pub semibold: Option<FontFile>,
    /// The bold face (a sans has one).
    pub bold: Option<FontFile>,
    /// Its licence text (SIL Open Font License 1.1): ship it with any binary that bundles the family.
    pub licence: &'static str,
}

/// A sans and a mono that go together, by family id. Every preset of the catalog is listed, linked or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preset {
    /// Its id (`"material"`): what `[fonts] preset` names and the cargo feature `preset-<id>` links.
    pub id: &'static str,
    /// One line about it.
    pub about: &'static str,
    /// The sans family's id.
    pub sans: &'static str,
    /// The mono family's id.
    pub mono: &'static str,
}

/// A face a renderer asks for: the text roles a theme uses (icons are `fusuma-icons`').
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    /// The sans, regular.
    Sans,
    /// The sans, medium (or the real regular face if unavailable).
    SansMedium,
    /// The sans, semibold (or the real bold face if unavailable).
    SansSemibold,
    /// The sans, bold.
    SansBold,
    /// The mono.
    Mono,
}

/// Which linked family fills each role. Built once from the settings ([`FontSet::choose`]); a renderer draws a
/// role whose family is `None` with its bitmap font.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FontSet {
    /// The sans family.
    pub sans: Option<&'static Family>,
    /// The mono family.
    pub mono: Option<&'static Family>,
}

/// Why a font choice cannot be met: it names the setting and the value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontError<'a> {
    /// No preset has this id.
    UnknownPreset(&'a str),
    /// No family of the catalog has this id.
    UnknownFamily(&'a str),
    /// The family is in the catalog but its cargo feature is off.
    NotLinked(&'a str),
    /// The family is a mono where a sans is asked for, or the other way round.
    WrongRole(&'a str),
}

impl core::fmt::Display for FontError<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::UnknownPreset(id) => write!(f, "no font preset '{id}'"),
            Self::UnknownFamily(id) => write!(f, "no font family '{id}' in the catalog"),
            Self::NotLinked(id) => write!(
                f,
                "font family '{id}' is not linked: turn on the cargo feature fusuma-fonts/{id}"
            ),
            Self::WrongRole(id) => {
                write!(f, "font family '{id}' is not for that role (sans or mono)")
            }
        }
    }
}

/// The linked family `id`.
#[must_use]
pub fn family(id: &str) -> Option<&'static Family> {
    FAMILIES.iter().find(|f| f.id == id)
}

/// Every linked face, including runtime-only weights: what a text engine registers.
pub fn files() -> impl Iterator<Item = &'static FontFile> {
    FAMILIES.iter().flat_map(|f| {
        core::iter::once(&f.regular)
            .chain(f.medium.as_ref())
            .chain(f.semibold.as_ref())
            .chain(f.bold.as_ref())
    })
}

impl FontSet {
    /// No family: every role is drawn with the bitmap font.
    pub const NONE: Self = Self {
        sans: None,
        mono: None,
    };

    /// The default: the first preset whose families are both linked, else the first linked sans and mono.
    #[must_use]
    pub fn default_set() -> Self {
        let first = |role| FAMILIES.iter().find(|f| f.role == role);
        let text = PRESETS
            .iter()
            .find_map(|p| Some((family(p.sans)?, family(p.mono)?)));
        Self {
            sans: text.map(|t| t.0).or_else(|| first(Role::Sans)),
            mono: text.map(|t| t.1).or_else(|| first(Role::Mono)),
        }
    }

    /// The set the settings ask for: a `preset`, and/or a `sans` and a `mono` family by id, each overriding the
    /// default's. Nothing asked: [`default_set`](Self::default_set).
    ///
    /// # Errors
    /// [`FontError`] naming an unknown preset or family, one whose feature is off, or one in the wrong role.
    pub fn choose<'a>(
        preset: Option<&'a str>,
        sans: Option<&'a str>,
        mono: Option<&'a str>,
    ) -> Result<Self, FontError<'a>> {
        let mut set = Self::default_set();
        if let Some(id) = preset {
            let p = PRESETS
                .iter()
                .find(|p| p.id == id)
                .ok_or(FontError::UnknownPreset(id))?;
            set.sans = Some(pick(p.sans, Role::Sans)?);
            set.mono = Some(pick(p.mono, Role::Mono)?);
        }
        if let Some(id) = sans {
            set.sans = Some(pick(id, Role::Sans)?);
        }
        if let Some(id) = mono {
            set.mono = Some(pick(id, Role::Mono)?);
        }
        Ok(set)
    }

    /// The family and actual file that draw `face`, if its family is set. Missing medium falls back to
    /// regular; missing semibold falls back to bold (or regular); missing bold falls back to regular.
    #[must_use]
    pub fn file(&self, face: Face) -> Option<(&'static Family, &'static FontFile)> {
        match face {
            Face::Sans => self.sans.map(|f| (f, &f.regular)),
            Face::SansMedium => self
                .sans
                .map(|f| (f, f.medium.as_ref().unwrap_or(&f.regular))),
            Face::SansSemibold => self.sans.map(|f| {
                (
                    f,
                    f.semibold
                        .as_ref()
                        .or(f.bold.as_ref())
                        .unwrap_or(&f.regular),
                )
            }),
            Face::SansBold => self
                .sans
                .map(|f| (f, f.bold.as_ref().unwrap_or(&f.regular))),
            Face::Mono => self.mono.map(|f| (f, &f.regular)),
        }
    }
}

impl Default for FontSet {
    fn default() -> Self {
        Self::default_set()
    }
}

/// The linked family `id` in `role`, or why not.
fn pick(id: &str, role: Role) -> Result<&'static Family, FontError<'_>> {
    // The catalog's ids, linked or not, are the presets' names plus the linked families; an id in neither is unknown.
    let known = CATALOG_IDS.contains(&id);
    let f = family(id).ok_or(if known {
        FontError::NotLinked(id)
    } else {
        FontError::UnknownFamily(id)
    })?;
    if f.role == role {
        Ok(f)
    } else {
        Err(FontError::WrongRole(id))
    }
}

include!(concat!(env!("OUT_DIR"), "/fonts.rs"));

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    #[test]
    fn the_default_features_link_the_fusuma_preset_and_it_is_the_default() {
        let set = FontSet::default_set();
        assert_eq!(set.sans.map(|f| f.id), Some("inter"));
        assert_eq!(set.mono.map(|f| f.id), Some("jetbrains-mono"));
        let (fam, file) = set.file(Face::SansBold).unwrap();
        assert_eq!((fam.name, file.bold), ("Inter", true));
        assert_eq!(set.file(Face::Mono).unwrap().1.family, "JetBrains Mono");
        assert_eq!(FontSet::default(), set);
        assert_eq!(FontSet::NONE.file(Face::Sans), None);
    }

    #[test]
    fn inter_runtime_weights_are_real_and_other_families_use_real_fallbacks() {
        let inter = family("inter").unwrap();
        let set = FontSet {
            sans: Some(inter),
            mono: None,
        };
        let regular = set.file(Face::Sans).unwrap().1;
        let medium = set.file(Face::SansMedium).unwrap().1;
        let semibold = set.file(Face::SansSemibold).unwrap().1;
        let bold = set.file(Face::SansBold).unwrap().1;
        if cfg!(feature = "runtime-weights") {
            assert_eq!((medium.weight, semibold.weight), (500, 600));
            assert_eq!(
                (medium.family, semibold.family),
                ("Inter Variable", "Inter Variable")
            );
            assert_ne!(medium.data, semibold.data);
            assert_ne!(medium.data, regular.data);
            assert_ne!(semibold.data, bold.data);
        } else {
            assert_eq!(medium.data, regular.data);
            assert_eq!(semibold.data, bold.data);
        }
        if let Some(roboto) = family("roboto") {
            let set = FontSet {
                sans: Some(roboto),
                mono: None,
            };
            assert_eq!(set.file(Face::SansMedium).unwrap().1.weight, 400);
            assert_eq!(set.file(Face::SansSemibold).unwrap().1.weight, 700);
        }
    }

    #[test]
    fn every_linked_file_is_truetype_with_its_licence() {
        assert!(!FAMILIES.is_empty());
        for f in files() {
            assert_eq!(&f.data[..4], &[0, 1, 0, 0], "{} is not TrueType", f.family);
            assert!(
                (15_000..150_000).contains(&f.data.len()),
                "{}: {} bytes",
                f.family,
                f.data.len()
            );
        }
        for f in FAMILIES {
            assert!(
                f.licence.contains("SIL OPEN FONT LICENSE Version 1.1"),
                "{}",
                f.id
            );
            assert_eq!(
                f.bold.is_some(),
                f.role == Role::Sans,
                "{}: a sans has a bold, a mono not",
                f.id
            );
        }
    }

    #[test]
    fn a_choice_names_what_is_wrong() {
        assert_eq!(
            FontSet::choose(None, None, None),
            Ok(FontSet::default_set())
        );
        assert_eq!(
            FontSet::choose(Some("fusuma"), None, None),
            Ok(FontSet::default_set())
        );
        assert_eq!(
            FontSet::choose(Some("nope"), None, None),
            Err(FontError::UnknownPreset("nope"))
        );
        assert_eq!(
            FontSet::choose(None, Some("comic"), None),
            Err(FontError::UnknownFamily("comic"))
        );
        assert_eq!(
            FontSet::choose(None, Some("jetbrains-mono"), None),
            Err(FontError::WrongRole("jetbrains-mono"))
        );
        assert_eq!(
            FontSet::choose(None, None, Some("inter")),
            Err(FontError::WrongRole("inter"))
        );
        let e = std::format!("{}", FontError::NotLinked("roboto"));
        assert!(e.contains("fusuma-fonts/roboto"), "{e}");
    }

    #[cfg(not(feature = "roboto"))]
    #[test]
    fn a_family_that_is_not_linked_says_which_feature_links_it() {
        assert_eq!(
            FontSet::choose(Some("material"), None, None),
            Err(FontError::NotLinked("roboto"))
        );
        assert_eq!(
            FontSet::choose(None, Some("roboto"), None),
            Err(FontError::NotLinked("roboto"))
        );
    }

    #[cfg(all(feature = "roboto", feature = "roboto-mono"))]
    #[test]
    fn a_preset_and_a_family_override_combine() {
        let set = FontSet::choose(Some("material"), None, Some("jetbrains-mono")).unwrap();
        assert_eq!(
            (set.sans.unwrap().name, set.mono.unwrap().name),
            ("Roboto", "JetBrains Mono")
        );
    }

    /// The cargo features of this crate are the catalog's families and presets, so a family cannot be listed in one
    /// and forgotten in the other.
    #[test]
    fn the_cargo_features_match_the_catalog() {
        let manifest = include_str!("../Cargo.toml");
        for id in CATALOG_IDS {
            assert!(
                manifest.contains(&std::format!("\n{id} = [")),
                "Cargo.toml has the feature {id}"
            );
        }
        for p in PRESETS {
            assert!(
                manifest.contains(&std::format!(
                    "\npreset-{} = [\"{}\", \"{}\"]",
                    p.id,
                    p.sans,
                    p.mono
                )),
                "Cargo.toml: preset-{}",
                p.id
            );
            assert!(
                manifest.contains(&std::format!("\"preset-{}\"", p.id)),
                "all-families has preset-{}",
                p.id
            );
        }
    }
}

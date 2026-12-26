//! The checks as data: what each target needs, read from `checks.toml` (built in) or a file of the user's own.

use serde::Deserialize;

/// The systems a check or an area can be limited to.
pub const SYSTEMS: [&str; 3] = ["macos", "linux", "windows"];

/// All the areas.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Checks {
    /// One per target (desktop, web, android...).
    pub area: Vec<Area>,
}

/// One target and what it needs.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Area {
    /// What a person types to name it: `web`, `android`.
    pub id: String,
    /// What the report calls it.
    pub title: String,
    /// One line about what it is for.
    #[serde(default)]
    pub about: String,
    /// The systems it makes sense on (all when empty): an iOS app is built on a Mac only.
    #[serde(default)]
    pub os: Vec<String>,
    /// A missing piece fails the run even when the area is not named (`core`, `desktop`).
    #[serde(default)]
    pub default: bool,
    /// What it needs.
    #[serde(default)]
    pub check: Vec<Check>,
}

/// One thing that must be there.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Check {
    /// What the report calls it.
    pub name: String,
    /// How to look for it.
    pub kind: Kind,
    /// Satisfied when any one of these is there (a C compiler is `cc` or `gcc` or `clang`).
    pub any: Vec<String>,
    /// What to do when it is not.
    pub hint: String,
    /// Whether the target can do without it.
    #[serde(default)]
    pub level: Level,
    /// The systems it applies to (all when empty).
    #[serde(default)]
    pub os: Vec<String>,
    /// A command that installs it; `fusuma-doctor fix` shows it and `--yes` runs it.
    #[serde(default)]
    pub fix: Option<String>,
    /// For a program: the oldest version that will do (`1.90.0`), read from `<program> --version`.
    #[serde(default)]
    pub min: Option<String>,
}

/// How a check looks for a thing.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// A program on `PATH` (or in cargo's bin directory).
    Command,
    /// A rustup target that is installed.
    RustTarget,
    /// A rustup toolchain that is installed.
    Toolchain,
    /// An environment variable that is set.
    Env,
    /// A file or directory.
    Path,
    /// A named, read-only host observation, not device acceptance.
    HostFact,
    /// A system library `pkg-config` knows.
    PkgConfig,
}

/// How much a missing thing matters.
#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// The target does not build without it.
    #[default]
    Required,
    /// The target builds; something is worse or slower.
    Optional,
}

/// The checks that come with the crate.
///
/// # Panics
/// Never in a released crate: a test parses the file.
#[must_use]
pub fn builtin() -> Checks {
    parse(include_str!("../checks.toml")).expect("the built-in checks.toml is valid")
}

/// Reads checks from TOML text and checks them: ids once, every check has something to look for, systems are known.
///
/// # Errors
/// A sentence saying what is wrong.
pub fn parse(text: &str) -> Result<Checks, String> {
    let checks: Checks = toml::from_str(text).map_err(|e| e.to_string())?;
    let mut seen: Vec<&str> = Vec::new();
    for a in &checks.area {
        if a.id.is_empty() || a.id.contains(char::is_whitespace) {
            return Err(format!("area {:?}: the id is a word without spaces", a.id));
        }
        if seen.contains(&a.id.as_str()) {
            return Err(format!("area {}: the id is used twice", a.id));
        }
        seen.push(&a.id);
        systems(&a.os).map_err(|e| format!("area {}: {e}", a.id))?;
        for c in &a.check {
            if c.any.is_empty() || c.any.iter().any(String::is_empty) {
                return Err(format!(
                    "area {}, check {}: `any` names at least one thing",
                    a.id, c.name
                ));
            }
            if let Some(v) = &c.min
                && (crate::probe::parse_version(v).is_none() || c.kind != Kind::Command)
            {
                {
                    return Err(format!(
                        "area {}, check {}: `min` is a version (1.2.3) and only for a command",
                        a.id, c.name
                    ));
                }
            }
            systems(&c.os).map_err(|e| format!("area {}, check {}: {e}", a.id, c.name))?;
        }
    }
    Ok(checks)
}

fn systems(list: &[String]) -> Result<(), String> {
    match list.iter().find(|s| !SYSTEMS.contains(&s.as_str())) {
        Some(bad) => Err(format!("os {bad:?} is not one of {}", SYSTEMS.join(", "))),
        None => Ok(()),
    }
}

impl Checks {
    /// This set with `other`'s areas added; an area of the same id is replaced.
    #[must_use]
    pub fn merged(mut self, other: Checks) -> Checks {
        for a in other.area {
            match self.area.iter_mut().find(|m| m.id == a.id) {
                Some(slot) => *slot = a,
                None => self.area.push(a),
            }
        }
        self
    }
}

//! Asking the checks of a machine and saying what came out.

use crate::model::{Area, Checks, Kind, Level};
use crate::probe::{Os, Probe};
use std::fmt::Write;

/// What one check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// There; this is which of `any` was.
    Yes(String),
    /// Not there.
    No,
    /// Not for this system.
    Skipped,
}

/// One check and what it found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// Its name.
    pub name: String,
    /// What it found.
    pub found: Found,
    /// Whether the target can do without it.
    pub level: Level,
    /// What to do when it is missing.
    pub hint: String,
}

/// One target and what its checks found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AreaReport {
    /// Its id.
    pub id: String,
    /// Its title.
    pub title: String,
    /// What it is for.
    pub about: String,
    /// False on a system the target is not built on (iOS off a Mac).
    pub applies: bool,
    /// Whether a missing piece fails the run: a named area, or one marked `default`.
    pub enforced: bool,
    /// Its checks, those for this system only.
    pub results: Vec<Finding>,
}

/// How an area stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Everything it needs is there.
    Ready,
    /// All it needs is there; something it would be better with is not.
    Warnings,
    /// Something it needs is not there.
    Missing,
    /// Not for this system.
    NotHere,
}

impl AreaReport {
    /// How it stands.
    #[must_use]
    pub fn verdict(&self) -> Verdict {
        if !self.applies {
            return Verdict::NotHere;
        }
        let gone = |l: Level| {
            self.results
                .iter()
                .any(|r| r.found == Found::No && r.level == l)
        };
        if gone(Level::Required) {
            Verdict::Missing
        } else if gone(Level::Optional) {
            Verdict::Warnings
        } else {
            Verdict::Ready
        }
    }

    /// Whether this area fails the run.
    #[must_use]
    pub fn fails(&self) -> bool {
        self.enforced && self.verdict() == Verdict::Missing
    }
}

/// What the doctor found on a machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// The system looked at.
    pub os: Os,
    /// The areas asked about.
    pub areas: Vec<AreaReport>,
}

impl Report {
    /// Whether the machine is as ready as the run asked (no enforced area misses something).
    #[must_use]
    pub fn ok(&self) -> bool {
        !self.areas.iter().any(AreaReport::fails)
    }
}

fn here(list: &[String], os: Os) -> bool {
    list.is_empty() || list.iter().any(|s| s == os.word())
}

fn look(area: &Area, probe: &dyn Probe, enforced: bool) -> AreaReport {
    let os = probe.os();
    let applies = here(&area.os, os);
    let results = if applies {
        area.check
            .iter()
            .map(|c| {
                let found = if !here(&c.os, os) {
                    Found::Skipped
                } else {
                    c.any
                        .iter()
                        .find(|w| probe.has(c.kind, w))
                        .map_or(Found::No, |w| Found::Yes(w.clone()))
                };
                Finding {
                    name: c.name.clone(),
                    found,
                    level: c.level,
                    hint: c.hint.clone(),
                }
            })
            .filter(|r| r.found != Found::Skipped)
            .collect()
    } else {
        Vec::new()
    };
    AreaReport {
        id: area.id.clone(),
        title: area.title.clone(),
        about: area.about.clone(),
        applies,
        enforced,
        results,
    }
}

/// Looks at the machine for the areas in `named` (all when none is named; then only the `default` ones fail the run).
///
/// # Errors
/// A sentence naming the unknown area and the known ones.
pub fn examine(checks: &Checks, probe: &dyn Probe, named: &[String]) -> Result<Report, String> {
    if let Some(bad) = named
        .iter()
        .find(|n| !checks.area.iter().any(|a| &a.id == *n))
    {
        let known: Vec<&str> = checks.area.iter().map(|a| a.id.as_str()).collect();
        return Err(format!(
            "no area called {bad:?}; known: {}",
            known.join(", ")
        ));
    }
    let areas = checks
        .area
        .iter()
        .filter(|a| named.is_empty() || named.contains(&a.id))
        .map(|a| look(a, probe, !named.is_empty() || a.default))
        .collect();
    Ok(Report {
        os: probe.os(),
        areas,
    })
}

/// The words for `kind`'s way of looking, for a person (`rustup target`).
#[must_use]
pub fn kind_words(kind: Kind) -> &'static str {
    match kind {
        Kind::Command => "program",
        Kind::RustTarget => "rustup target",
        Kind::Toolchain => "rustup toolchain",
        Kind::Env => "variable",
        Kind::Path => "path",
        Kind::PkgConfig => "library",
    }
}

/// The report as text; `color` adds ANSI colours.
#[must_use]
pub fn render(report: &Report, color: bool) -> String {
    let paint = |code: &str, s: &str| {
        if color {
            format!("\x1b[{code}m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    };
    let mut out = format!("Fusuma doctor ({})\n", report.os.word());
    for a in &report.areas {
        let mark = match (a.verdict(), a.enforced) {
            (Verdict::Ready, _) => paint("32", "[✓]"),
            (Verdict::Warnings, _) => paint("33", "[!]"),
            (Verdict::Missing, true) => paint("31", "[✗]"),
            (Verdict::Missing, false) => paint("33", "[–]"),
            (Verdict::NotHere, _) => paint("2", "[ ]"),
        };
        let _ = writeln!(out, "\n{mark} {}", a.title);
        if !a.applies {
            let _ = writeln!(out, "    not built on {}", report.os.word());
            continue;
        }
        for r in &a.results {
            match &r.found {
                Found::Yes(what) if *what != r.name => {
                    let _ = writeln!(out, "    {} {} ({what})", paint("32", "✓"), r.name);
                }
                Found::Yes(_) => {
                    let _ = writeln!(out, "    {} {}", paint("32", "✓"), r.name);
                }
                Found::No => {
                    let (sign, code) = if r.level == Level::Required {
                        ("✗", "31")
                    } else {
                        ("!", "33")
                    };
                    let opt = if r.level == Level::Optional {
                        " (optional)"
                    } else {
                        ""
                    };
                    let _ = writeln!(out, "    {} {}{opt}: {}", paint(code, sign), r.name, r.hint);
                }
                Found::Skipped => {}
            }
        }
    }
    let _ = writeln!(out, "\n{}", summary(report));
    out
}

/// The last line: what is wrong, or that all is well.
#[must_use]
pub fn summary(report: &Report) -> String {
    let failing: Vec<&str> = report
        .areas
        .iter()
        .filter(|a| a.fails())
        .map(|a| a.id.as_str())
        .collect();
    if !failing.is_empty() {
        return format!("Not ready: {} (see ✗ above).", failing.join(", "));
    }
    let unset: Vec<&str> = report
        .areas
        .iter()
        .filter(|a| a.applies && a.verdict() == Verdict::Missing)
        .map(|a| a.id.as_str())
        .collect();
    if unset.is_empty() {
        "No problems found.".to_string()
    } else {
        format!(
            "Ready for what you asked. Not set up (name one to check it, e.g. `fusuma-doctor {}`): {}.",
            unset[0],
            unset.join(", ")
        )
    }
}

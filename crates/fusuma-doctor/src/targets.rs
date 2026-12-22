//! Layered doctor target selection. A selection expresses intent, not support.

use crate::Checks;
use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TargetFile {
    targets: Vec<String>,
}

/// Resolve target areas: explicit command areas replace project targets, which
/// replace user targets. No selected areas preserves the original doctor default.
/// Every supplied layer is validated, including one overridden by a later layer.
///
/// # Errors
/// An unreadable, invalid, empty, duplicate or unknown target layer is rejected.
pub fn select_targets(
    checks: &Checks,
    user: Option<(&Path, &str)>,
    project: Option<(&Path, &str)>,
    command: &[String],
) -> Result<Vec<String>, String> {
    let mut selected = Vec::new();
    for (path, contents) in [user, project].into_iter().flatten() {
        let source = path.display();
        let layer: TargetFile = toml::from_str(contents).map_err(|e| format!("{source}: {e}"))?;
        if layer.targets.is_empty() {
            return Err(format!("{source}: targets must not be empty"));
        }
        let mut seen = BTreeSet::new();
        for name in &layer.targets {
            if !checks.area.iter().any(|area| area.id == *name) {
                return Err(format!("{source}: unknown targets entry {name:?}"));
            }
            if !seen.insert(name) {
                return Err(format!("{source}: duplicate targets entry {name:?}"));
            }
        }
        selected = layer.targets;
    }
    if !command.is_empty() {
        selected = command.to_vec();
    }
    Ok(selected)
}

/// Read an optional layer. Missing files mean no override; other IO failures
/// are errors rather than silently dropping a requested project configuration.
///
/// # Errors
/// The path exists but cannot be read as UTF-8.
pub fn read_target_layer(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(contents) => Ok(Some(contents)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// The per-user override; no directory is created. On Unix honor absolute
/// XDG_CONFIG_HOME, falling back to HOME/.config; on Windows use APPDATA.
#[must_use]
pub fn user_targets_path() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
    }?;
    Some(base.join("fusuma").join("targets.toml"))
}

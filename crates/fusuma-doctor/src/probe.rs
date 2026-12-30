//! Looking at the machine. `Probe` is the one door to it, so every rule above it is tested with a made-up machine.

use crate::model::Kind;
use std::cell::OnceCell;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The systems the doctor knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    /// macOS.
    Macos,
    /// Linux (a phone's too).
    Linux,
    /// Windows.
    Windows,
    /// Anything else: only checks for every system apply.
    Other,
}

impl Os {
    /// The system this was built for.
    #[must_use]
    pub fn current() -> Os {
        match std::env::consts::OS {
            "macos" => Os::Macos,
            "linux" => Os::Linux,
            "windows" => Os::Windows,
            _ => Os::Other,
        }
    }

    /// The word `os = [...]` uses.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Os::Macos => "macos",
            Os::Linux => "linux",
            Os::Windows => "windows",
            Os::Other => "other",
        }
    }
}

/// What a machine has.
pub trait Probe {
    /// The system.
    fn os(&self) -> Os;
    /// Whether `what` of this `kind` is there.
    fn has(&self, kind: Kind, what: &str) -> bool;
    /// What `program --version` prints, when it runs.
    fn version(&self, program: &str) -> Option<String>;
}

/// The machine the program runs on.
#[derive(Debug, Default)]
pub struct System {
    targets: OnceCell<String>,
    toolchains: OnceCell<String>,
}

impl System {
    /// A probe of this machine.
    #[must_use]
    pub fn new() -> System {
        System::default()
    }
}

/// What a program prints, or nothing when it is not there or fails.
fn output_of(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

fn home() -> Option<String> {
    env("HOME").or_else(|| env("USERPROFILE"))
}

impl Probe for System {
    fn os(&self) -> Os {
        Os::current()
    }

    fn version(&self, program: &str) -> Option<String> {
        Some(output_of(program, &["--version"])).filter(|s| !s.is_empty())
    }

    fn has(&self, kind: Kind, what: &str) -> bool {
        match kind {
            Kind::Command => on_path(what, env("PATH").as_deref(), home().as_deref()),
            Kind::RustTarget => {
                let list = self
                    .targets
                    .get_or_init(|| output_of("rustup", &["target", "list", "--installed"]));
                target_listed(list, what)
            }
            Kind::Toolchain => {
                let list = self
                    .toolchains
                    .get_or_init(|| output_of("rustup", &["toolchain", "list"]));
                toolchain_listed(list, what)
            }
            Kind::Env => env(what).is_some(),
            Kind::Path => {
                expand(what, &env, home().as_deref()).is_some_and(|p| Path::new(&p).exists())
            }
            Kind::HostFact => host_fact(what),
            Kind::PkgConfig => ["pkg-config", "pkgconf"].iter().any(|p| {
                Command::new(p)
                    .args(["--exists", what])
                    .status()
                    .is_ok_and(|s| s.success())
            }),
        }
    }
}

/// Interprets untrusted, host-reported indicators; a match is not device or session authentication.
#[must_use]
#[doc(hidden)]
pub fn phone_host_fact(
    fact: &str,
    os_release: &str,
    model: &str,
    desktop: &str,
    session: &str,
    socket: bool,
) -> bool {
    match fact {
        "pureos" => {
            let mut ids = os_release
                .lines()
                .filter_map(|line| line.strip_prefix("ID="));
            let id = ids.next();
            ids.next().is_none() && matches!(id, Some("pureos" | "\"pureos\"" | "'pureos'"))
        }
        "librem5" => matches!(
            model.trim_end_matches('\0').trim(),
            "Purism Librem 5" | "Purism Librem 5r4" | "Purism Librem 5r6" | "Librem 5"
        ),
        "phosh-wayland" => {
            session.eq_ignore_ascii_case("wayland")
                && desktop.split(':').any(|s| s.eq_ignore_ascii_case("phosh"))
                && socket
        }
        _ => false,
    }
}

// This is the architecture of the Doctor executable, not an authenticated CPU or kernel observation.
fn phone_process_arch(arch: &str) -> bool {
    arch == "aarch64"
}

fn host_fact(fact: &str) -> bool {
    if Os::current() != Os::Linux {
        return false;
    }
    if fact == "process-aarch64" {
        return phone_process_arch(std::env::consts::ARCH);
    }
    let os_release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let model = std::fs::read_to_string("/sys/firmware/devicetree/base/model").unwrap_or_default();
    let desktop = env("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let session = env("XDG_SESSION_TYPE").unwrap_or_default();
    let socket = wayland_socket();
    phone_host_fact(fact, &os_release, &model, &desktop, &session, socket)
}

#[cfg(unix)]
fn wayland_socket() -> bool {
    use std::os::unix::fs::FileTypeExt;
    let Some(runtime) = env("XDG_RUNTIME_DIR") else {
        return false;
    };
    let Some(display) = env("WAYLAND_DISPLAY") else {
        return false;
    };
    let path = Path::new(&display);
    // Do not accept relative runtime directories, absolute display paths or traversals.
    if !Path::new(&runtime).is_absolute()
        || path.components().count() != 1
        || !matches!(
            path.components().next(),
            Some(std::path::Component::Normal(_))
        )
    {
        return false;
    }
    std::fs::metadata(Path::new(&runtime).join(path)).is_ok_and(|m| m.file_type().is_socket())
}

#[cfg(not(unix))]
fn wayland_socket() -> bool {
    false
}

/// Whether `rustup target list --installed` printed `target`.
#[must_use]
pub fn target_listed(output: &str, target: &str) -> bool {
    output.lines().any(|l| l.trim() == target)
}

/// Whether `rustup toolchain list` printed the toolchain `name`: `nightly` is `nightly-aarch64-apple-darwin`, not the dated
/// `nightly-2026-09-15-...` (a date starts with a digit, a host with a letter).
#[must_use]
pub fn toolchain_listed(output: &str, name: &str) -> bool {
    output
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .any(|t| {
            t == name
                || t.strip_prefix(name)
                    .and_then(|rest| rest.strip_prefix('-'))
                    .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_alphabetic()))
        })
}

/// `path` with `~` as the home and `$VAR` as the variable; `None` when one of them is not set (an unset variable must not
/// make `$ANDROID_HOME/ndk` mean `/ndk`).
#[must_use]
pub fn expand(
    path: &str,
    var: &dyn Fn(&str) -> Option<String>,
    home: Option<&str>,
) -> Option<String> {
    let mut out = String::new();
    let rest = if let Some(r) = path.strip_prefix('~') {
        out.push_str(home?);
        r
    } else {
        path
    };
    let mut chars = rest.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '$' {
            out.push(c);
            continue;
        }
        let mut name = String::new();
        while let Some(&n) = chars.peek() {
            if n.is_ascii_alphanumeric() || n == '_' {
                name.push(n);
                chars.next();
            } else {
                break;
            }
        }
        if name.is_empty() {
            out.push('$');
        } else {
            out.push_str(&var(&name)?);
        }
    }
    Some(out)
}

/// Whether the program `name` is in a directory of `path` (the list `PATH` holds) or in cargo's own, which a job's shell
/// often leaves out.
fn on_path(name: &str, path: Option<&str>, home: Option<&str>) -> bool {
    let mut dirs: Vec<PathBuf> = path
        .map(|p| std::env::split_paths(p).collect())
        .unwrap_or_default();
    if let Some(h) = home {
        dirs.push(Path::new(h).join(".cargo").join("bin"));
    }
    let names = if cfg!(windows) && Path::new(name).extension().is_none() {
        vec![
            format!("{name}.exe"),
            format!("{name}.cmd"),
            format!("{name}.bat"),
            name.to_string(),
        ]
    } else {
        vec![name.to_string()]
    };
    dirs.iter()
        .any(|d| names.iter().any(|n| d.join(n).is_file()))
}

/// The first `1.2.3` (or `1.2`) in `text`: tools print `rustc 1.90.0 (abc 2026-01-01)`; a date's `2026-01-01` is not one
/// because only dots join the numbers.
#[must_use]
pub fn parse_version(text: &str) -> Option<Vec<u64>> {
    text.split_whitespace().find_map(|w| {
        let w = w.trim_start_matches('v');
        let core = w.split(['-', '+']).next().unwrap_or("");
        let parts: Vec<u64> = core.split('.').map_while(|p| p.parse().ok()).collect();
        (parts.len() >= 2 && parts.len() == core.split('.').count()).then_some(parts)
    })
}

/// Whether the version in `printed` is at least `min` (a missing part is 0).
#[must_use]
pub fn at_least(printed: &str, min: &str) -> bool {
    let (Some(a), Some(b)) = (parse_version(printed), parse_version(min)) else {
        return false;
    };
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (
            a.get(i).copied().unwrap_or(0),
            b.get(i).copied().unwrap_or(0),
        );
        if x != y {
            return x > y;
        }
    }
    true
}

#[cfg(test)]
mod phone_process_arch_tests {
    #[test]
    fn requires_exact_aarch64_process_architecture() {
        assert!(super::phone_process_arch("aarch64"));
        for arch in ["", "x86_64", "arm", "aarch64-unknown-linux-gnu", "AARCH64"] {
            assert!(!super::phone_process_arch(arch), "{arch}");
        }
    }
}

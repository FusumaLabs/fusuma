//! A deliberately small, offline Linux Wayland project scaffold.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

pub(crate) fn package_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 63
        && s.as_bytes()[0].is_ascii_lowercase()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !s.ends_with('-')
        && !s.contains("--")
        && ![
            "fusuma",
            "fusuma-platform-desktop",
            "std",
            "core",
            "alloc",
            "proc-macro",
            "test",
            "build",
            "deps",
            "examples",
            "incremental",
            "async",
            "await",
            "crate",
            "self",
            "super",
            "type",
            "mod",
            "fn",
            "move",
            "ref",
            "use",
            "where",
            "loop",
            "match",
            "const",
            "static",
            "struct",
            "enum",
            "trait",
            "impl",
            "dyn",
            "for",
            "while",
            "if",
            "else",
            "return",
            "break",
            "continue",
            "let",
            "mut",
            "pub",
            "in",
            "as",
            "unsafe",
            "extern",
            "false",
            "true",
            "abstract",
            "become",
            "box",
            "do",
            "final",
            "gen",
            "macro",
            "override",
            "priv",
            "try",
            "typeof",
            "unsized",
            "virtual",
            "yield",
        ]
        .contains(&s)
}

pub(crate) fn app_id_ok(s: &str) -> bool {
    s.len() <= 255
        && s.split('.').count() >= 3
        && s.split('.').all(|part| {
            !part.is_empty()
                && part.as_bytes()[0].is_ascii_alphabetic()
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
}

fn title_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.trim() == s
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b' ' || b == b'-' || b == b'_')
}

/// Create only a new directory. On an I/O failure an incomplete directory is left for inspection.
pub(crate) fn create(
    destination: &Path,
    package: &str,
    app_id: &str,
    title: &str,
) -> Result<(), String> {
    if !package_ok(package) {
        return Err("package must be lowercase ASCII, starting with a letter, with digits and single internal hyphens".into());
    }
    if !app_id_ok(app_id) {
        return Err(
            "app ID must have at least three dot-separated ASCII identifier components".into(),
        );
    }
    if !title_ok(title) {
        return Err("title must be 1–64 ASCII letters, digits, spaces, hyphens or underscores, with no outer spaces".into());
    }
    // create_dir is exclusive: an existing file, directory or symlink is never replaced.
    fs::create_dir(destination).map_err(|e| {
        format!(
            "cannot create new project directory {}: {e}",
            destination.display()
        )
    })?;
    fs::create_dir(destination.join("src")).map_err(|e| format!("cannot create src: {e}"))?;
    fs::create_dir(destination.join(".fusuma"))
        .map_err(|e| format!("cannot create .fusuma: {e}"))?;
    let manifest = format!(
        "[package]\nname = \"{package}\"\nversion = \"0.1.0\"\nedition = \"2024\"\nrust-version = \"1.90\"\n\n[dependencies]\nfusuma = \"=0.4.0\"\nfusuma-platform-desktop = \"=0.4.0\"\n\n[workspace]\n"
    );
    let main = include_str!("scaffold_linux_main.rs.in")
        .replace("@TITLE@", title)
        .replace("@APP_ID@", app_id);
    let desktop = format!(
        "[Desktop Entry]\nType=Application\nName={title}\nExec={package}\nTerminal=false\nCategories=Utility;\n"
    );
    let profile = format!(
        "schema = 1\nprofile = \"linux-wayland\"\napp_id = \"{app_id}\"\npackage = \"{package}\"\n"
    );
    let readme = format!(
        "# {title}\n\nA small Fusuma 0.4.0 Wayland-host starter. Profile: `linux-wayland`; app ID: `{app_id}`. `fusuma.project.toml` is starter metadata, not yet an SDK resolver; `.fusuma/targets.toml` selects Doctor prerequisite areas.\n\nRun `cargo generate-lockfile`, inspect and commit Cargo.lock. For an explicit offline build and artifact plan, run `fusuma-doctor plan-linux . --target aarch64-unknown-linux-gnu --target-dir /absolute/path/to/new-target`; the parent must exist and the target directory must be new. Select the target matching your toolchain and compatible runtime host. The plan does not execute commands. To install, copy the built `{package}` executable to a directory on PATH and `{app_id}.desktop` to an appropriate applications directory. The desktop entry, Wayland app ID and executable name must stay in sync.\n\nThis starter does not package, install, sign, select a device, or prove an OS, shell, IME, accessibility, or physical-device capability. Phosh, Plasma Mobile and Sxmo need separate qualification; confined Ubuntu Touch requires a different host. Dependencies are published versions, not paths into a Fusuma checkout. Network and toolchain access are needed for initial lockfile generation.\n"
    );
    for (name, contents) in [
        ("Cargo.toml".to_string(), manifest),
        ("src/main.rs".to_string(), main),
        (format!("{app_id}.desktop"), desktop),
        ("fusuma.project.toml".to_string(), profile),
        (
            ".fusuma/targets.toml".to_string(),
            "targets = [\"core\", \"linux-phone\"]\n".to_string(),
        ),
        ("README.md".to_string(), readme),
    ] {
        let path = destination.join(name);
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| format!("cannot create {}: {e}", path.display()))?;
        file.write_all(contents.as_bytes())
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    fn root() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "fusuma-scaffold-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).expect("new temporary directory");
        dir
    }
    #[test]
    fn generated_identity_is_consistent_and_existing_projects_are_not_touched() {
        let root = root();
        let project = root.join("phone");
        create(
            &project,
            "pocket-notes",
            "org.example.PocketNotes",
            "Pocket Notes",
        )
        .expect("create");
        let manifest = fs::read_to_string(project.join("Cargo.toml")).expect("manifest");
        assert!(manifest.contains("name = \"pocket-notes\""));
        assert!(manifest.contains("fusuma = \"=0.4.0\""));
        assert!(manifest.contains("[workspace]"));
        let source = fs::read_to_string(project.join("src/main.rs")).expect("source");
        assert!(source.contains("title: \"Pocket Notes\""));
        assert!(source.contains("app_id: Some(\"org.example.PocketNotes\")"));
        assert!(!source.contains("@TITLE@"));
        let desktop =
            fs::read_to_string(project.join("org.example.PocketNotes.desktop")).expect("desktop");
        assert_eq!(
            desktop,
            "[Desktop Entry]\nType=Application\nName=Pocket Notes\nExec=pocket-notes\nTerminal=false\nCategories=Utility;\n"
        );
        let profile = fs::read_to_string(project.join("fusuma.project.toml")).expect("profile");
        assert!(profile.contains("profile = \"linux-wayland\""));
        assert!(profile.contains("app_id = \"org.example.PocketNotes\""));
        assert_eq!(
            fs::read_to_string(project.join(".fusuma/targets.toml")).expect("targets"),
            "targets = [\"core\", \"linux-phone\"]\n"
        );
        let another = root.join("other");
        create(&another, "weather", "net.example.Weather", "Weather").expect("second project");
        assert!(
            fs::read_to_string(another.join("src/main.rs"))
                .expect("source")
                .contains("app_id: Some(\"net.example.Weather\")")
        );
        assert!(
            fs::read_to_string(another.join("Cargo.toml"))
                .expect("manifest")
                .contains("name = \"weather\"")
        );
        assert!(create(&project, "different", "org.example.Other", "Other").is_err());
        assert_eq!(
            fs::read_to_string(project.join("Cargo.toml")).expect("still present"),
            manifest
        );
        fs::remove_dir_all(root).expect("remove our fixture");
    }
    #[test]
    fn invalid_identity_never_creates_any_directory() {
        let root = root();
        for (i, (package, id, title)) in [
            ("../a", "org.example.App", "App"),
            ("hello--there", "org.example.App", "App"),
            ("fusuma", "org.example.App", "App"),
            ("gen", "org.example.App", "App"),
            ("ok", "org..App", "App"),
            ("ok", "org.example.App", "Bad\nExec=evil"),
            ("ok", "org.example.App", "\"evil\""),
        ]
        .into_iter()
        .enumerate()
        {
            let dest = root.join(i.to_string());
            assert!(create(&dest, package, id, title).is_err());
            assert!(!dest.exists());
        }
        fs::remove_dir_all(root).expect("remove our fixture");
    }
}

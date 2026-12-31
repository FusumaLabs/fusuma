//! A read-only plan for an unmodified Linux Wayland starter.
use std::fs;
use std::path::{Component, Path, PathBuf};

fn regular(path: &Path) -> Result<(), String> {
    if !fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file()) {
        return Err(format!("expected a regular file: {}", path.display()));
    }
    Ok(())
}

fn read(path: &Path) -> Result<String, String> {
    regular(path)?;
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn quoted(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn identity(profile: &str) -> Result<(&str, &str), String> {
    let mut lines = profile.lines();
    if lines.next() != Some("schema = 1") || lines.next() != Some("profile = \"linux-wayland\"") {
        return Err("unsupported starter profile".into());
    }
    fn value<'a>(line: Option<&'a str>, prefix: &str) -> Option<&'a str> {
        line.and_then(|s| s.strip_prefix(prefix))
            .and_then(|s| s.strip_suffix('"'))
    }
    let id = value(lines.next(), "app_id = \"").ok_or("invalid app ID")?;
    let package = value(lines.next(), "package = \"").ok_or("invalid package")?;
    if lines.next().is_some()
        || !crate::scaffold::app_id_ok(id)
        || !crate::scaffold::package_ok(package)
    {
        return Err("invalid starter identity".into());
    }
    Ok((package, id))
}

/// Validates inputs and returns an actionable plan; never invokes tools or creates files.
pub(crate) fn plan(project: &Path, target: &str, target_dir: &Path) -> Result<String, String> {
    if !["aarch64-unknown-linux-gnu", "x86_64-unknown-linux-gnu"].contains(&target) {
        return Err("target must be aarch64-unknown-linux-gnu or x86_64-unknown-linux-gnu".into());
    }
    let root = project
        .canonicalize()
        .map_err(|e| format!("project: {e}"))?;
    let (package, app_id) = {
        let profile = read(&root.join("fusuma.project.toml"))?;
        let (package, app_id) = identity(&profile)?;
        (package.to_owned(), app_id.to_owned())
    };
    let manifest = read(&root.join("Cargo.toml"))?;
    let expected = format!(
        "[package]\nname = \"{package}\"\nversion = \"0.1.0\"\nedition = \"2024\"\nrust-version = \"1.90\"\n\n[dependencies]\nfusuma = \"=0.4.0\"\nfusuma-platform-desktop = \"=0.4.0\"\n\n[workspace]\n"
    );
    if manifest != expected {
        return Err("manifest differs from generated starter; review and build manually".into());
    }
    regular(&root.join("Cargo.lock"))?;
    regular(&root.join("src/main.rs"))?;
    if !target_dir.is_absolute()
        || target_dir
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return Err("target directory must be an absolute path without . or ..".into());
    }
    let name = target_dir
        .file_name()
        .ok_or("target directory needs a final name")?;
    let parent = target_dir
        .parent()
        .ok_or("target directory needs a parent")?
        .canonicalize()
        .map_err(|e| format!("target directory parent: {e}"))?;
    let target_dir: PathBuf = parent.join(name);
    match fs::symlink_metadata(&target_dir) {
        Ok(_) => return Err("target directory already exists; choose a fresh path".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("cannot inspect target directory: {e}")),
    }
    let manifest_path = root.join("Cargo.toml");
    let artifact = target_dir.join(target).join("debug").join(&package);
    let show = |p: &Path| {
        p.to_str()
            .map(quoted)
            .ok_or_else(|| "paths must be UTF-8".to_string())
    };
    let (m, d, a) = (show(&manifest_path)?, show(&target_dir)?, show(&artifact)?);
    Ok(format!(
        "Linux Wayland starter plan (read-only; no command executed)\nproject: {}\nprofile: linux-wayland\napp ID: {app_id}\npackage: {package}\ntarget: {target}\ntarget directory: {d}\nmanifest: {m}\nlockfile: {}\nartifact: {a}\n\nRun Doctor in the project directory: fusuma-doctor core linux-phone\nBuild from the project directory: cargo build --locked --offline --manifest-path {m} --target {target} --target-dir {d} --bin {package}\nRun on a compatible Linux Wayland host after a successful build: {a}\nRecord source, Cargo.lock, toolchain and artifact hashes separately. This plan does not authenticate inputs, validate the lock graph, build, select a device or verify runtime/ABI.\n",
        show(&root)?,
        show(&root.join("Cargo.lock"))?
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    fn fixture() -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "fusuma-linux-plan-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).expect("new test directory");
        crate::scaffold::create(
            &root.join("project"),
            "phone-app",
            "org.example.Phone",
            "Phone",
        )
        .expect("starter");
        fs::write(root.join("project/Cargo.lock"), "synthetic lock\n").expect("lock");
        root
    }
    #[test]
    fn plan_binds_explicit_target_project_and_fresh_artifact_without_writing() {
        let root = fixture();
        let project = root.join("project");
        let target = root.join("fresh target");
        let text = plan(&project, "aarch64-unknown-linux-gnu", &target).expect("plan");
        assert!(text.contains("--locked --offline"));
        assert!(text.contains("--target aarch64-unknown-linux-gnu"));
        assert!(
            text.replace('\\', "/")
                .contains("fresh target/aarch64-unknown-linux-gnu/debug/phone-app'")
        );
        assert!(text.contains("org.example.Phone"));
        assert!(!target.exists());
        fs::remove_dir_all(root).expect("fixture cleanup");
    }
    #[test]
    fn invalid_identity_target_manifest_lock_or_output_refuses_plan() {
        let root = fixture();
        let project = root.join("project");
        let out = root.join("target");
        assert!(plan(&project, "wasm32-unknown-unknown", &out).is_err());
        assert!(plan(&project, "x86_64-unknown-linux-gnu", Path::new("relative")).is_err());
        fs::create_dir(&out).expect("existing output");
        assert!(plan(&project, "x86_64-unknown-linux-gnu", &out).is_err());
        let fresh = root.join("fresh");
        fs::remove_file(project.join("Cargo.lock")).expect("lock");
        assert!(plan(&project, "x86_64-unknown-linux-gnu", &fresh).is_err());
        fs::write(project.join("Cargo.lock"), "lock").expect("lock");
        fs::write(project.join("Cargo.toml"), "[package]\nname = \"other\"\n").expect("manifest");
        assert!(plan(&project, "x86_64-unknown-linux-gnu", &fresh).is_err());
        fs::write(project.join("fusuma.project.toml"), "schema = 1\nprofile = \"linux-wayland\"\napp_id = \"org.example.Phone\"\npackage = \"../bad\"\n").expect("profile");
        assert!(plan(&project, "x86_64-unknown-linux-gnu", &fresh).is_err());
        assert!(!fresh.exists());
        fs::remove_dir_all(root).expect("fixture cleanup");
    }
}

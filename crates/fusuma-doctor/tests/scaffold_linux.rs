//! The installed tool writes a fresh starter without modifying existing projects.
use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);
fn fixture() -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!(
        "fusuma-scaffold-cli-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&path).expect("new fixture");
    path
}

#[test]
fn cli_linux_plan_rejects_invalid_inputs_and_never_invokes_tools() {
    let root = fixture();
    let project = root.join("phone");
    let doctor = env!("CARGO_BIN_EXE_fusuma-doctor");
    assert!(
        Command::new(doctor)
            .args(["scaffold-linux"])
            .arg(&project)
            .args([
                "--package",
                "phone-app",
                "--app-id",
                "org.example.Phone",
                "--title",
                "Phone",
            ])
            .status()
            .expect("scaffold")
            .success()
    );
    let output = root.join("new target");
    let invoke = |target: &str| {
        Command::new(doctor)
            .args(["plan-linux"])
            .arg(&project)
            .args(["--target", target, "--target-dir"])
            .arg(&output)
            .env("PATH", "")
            .output()
            .expect("doctor runs")
    };
    let missing = invoke("aarch64-unknown-linux-gnu");
    assert_eq!(missing.status.code(), Some(2));
    assert!(missing.stdout.is_empty());
    fs::write(project.join("Cargo.lock"), "synthetic lock\n").expect("lock");
    let good = invoke("aarch64-unknown-linux-gnu");
    assert!(good.status.success());
    let plan = String::from_utf8(good.stdout).expect("UTF-8");
    assert!(plan.contains("--locked --offline"));
    assert!(plan.contains("--target aarch64-unknown-linux-gnu"));
    assert!(
        plan.replace('\\', "/")
            .contains("new target/aarch64-unknown-linux-gnu/debug/phone-app'")
    );
    assert!(!output.exists());
    let bad = invoke("wasm32-unknown-unknown");
    assert_eq!(bad.status.code(), Some(2));
    assert!(bad.stdout.is_empty());
    fs::remove_dir_all(root).expect("remove our fixture");
}

#[test]
fn cli_creates_only_new_destination_and_rejects_bad_inputs() {
    let root = fixture();
    let dest = root.join("phone");
    let invoke = |dir: &std::path::Path, title: &str| {
        Command::new(env!("CARGO_BIN_EXE_fusuma-doctor"))
            .args(["scaffold-linux"])
            .arg(dir)
            .args([
                "--package",
                "phone-app",
                "--app-id",
                "org.example.Phone",
                "--title",
                title,
            ])
            .output()
            .expect("doctor runs")
    };
    assert!(invoke(&dest, "Phone App").status.success());
    let before = fs::read(dest.join("src/main.rs")).expect("generated source");
    assert_eq!(invoke(&dest, "Different").status.code(), Some(2));
    assert_eq!(
        fs::read(dest.join("src/main.rs")).expect("unchanged"),
        before
    );
    let invalid = root.join("invalid");
    assert_eq!(invoke(&invalid, "bad\nExec=oops").status.code(), Some(2));
    assert!(!invalid.exists());
    fs::remove_dir_all(root).expect("remove our fixture");
}

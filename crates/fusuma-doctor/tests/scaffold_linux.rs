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

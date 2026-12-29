//! Snapshot inspection never invokes adb or discloses a serial in its output.
use std::io::Write;
use std::process::{Command, Stdio};

fn inspect(args: &[&str], input: &[u8]) -> std::process::Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_fusuma-doctor"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start doctor");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(input)
        .expect("write snapshot");
    child.wait_with_output().expect("read result")
}

#[test]
fn regression_android_snapshot_requires_an_exact_ready_identity() {
    let list = b"List of devices attached\nprivate-phone\tdevice product:example\nprivate-other\tunauthorized\n";
    for (args, code, message) in [
        (vec!["android-device"], 1, "Multiple"),
        (
            vec!["android-device", "--serial", "private"],
            1,
            "No selected",
        ),
        (
            vec!["android-device", "--serial", "private-other"],
            1,
            "unauthorized",
        ),
        (
            vec!["android-device", "--serial", "private-phone"],
            0,
            "Snapshot only",
        ),
    ] {
        let output = inspect(&args, list);
        assert_eq!(output.status.code(), Some(code));
        let text = String::from_utf8(output.stdout).expect("UTF-8");
        assert!(text.contains(message), "{text}");
        assert!(!text.contains("private"), "{text}");
    }
}

#[test]
fn malformed_snapshot_and_wrong_use_are_not_success() {
    for (args, input, code) in [
        (vec!["android-device"], b"adb failed".as_slice(), 1),
        (vec!["android-device"], b"\xff".as_slice(), 2),
        (vec!["android-device", "--serial"], b"".as_slice(), 2),
    ] {
        let output = inspect(&args, input);
        assert_eq!(output.status.code(), Some(code));
    }
}

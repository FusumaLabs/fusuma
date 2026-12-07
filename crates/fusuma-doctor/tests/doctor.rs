#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The doctor against made-up machines.

use fusuma_doctor::{
    Checks, Finding, Found, Kind, Level, Os, Probe, Verdict, builtin, examine, expand, parse,
    render, summary, target_listed, toolchain_listed,
};
use std::collections::HashSet;

/// A machine: its system and the things it has, as `kind:name`.
struct Machine {
    os: Os,
    has: HashSet<String>,
}

fn machine(os: Os, has: &[&str]) -> Machine {
    Machine {
        os,
        has: has.iter().map(|s| (*s).to_string()).collect(),
    }
}

fn key(kind: Kind, what: &str) -> String {
    format!("{kind:?}:{what}")
}

impl Probe for Machine {
    fn os(&self) -> Os {
        self.os
    }
    fn has(&self, kind: Kind, what: &str) -> bool {
        self.has.contains(&key(kind, what))
    }
}

fn small() -> Checks {
    parse(
        r#"
[[area]]
id = "web"
title = "Web"
default = true
  [[area.check]]
  name = "target"
  kind = "rust-target"
  any = ["wasm32-unknown-unknown"]
  hint = "rustup target add wasm32-unknown-unknown"
  [[area.check]]
  name = "opt"
  kind = "command"
  any = ["wasm-opt"]
  hint = "install binaryen"
  level = "optional"

[[area]]
id = "ios"
title = "iOS"
os = ["macos"]
  [[area.check]]
  name = "xcode"
  kind = "command"
  any = ["xcodebuild"]
  hint = "install Xcode"

[[area]]
id = "esp"
title = "ESP"
  [[area.check]]
  name = "espflash"
  kind = "command"
  any = ["espflash"]
  hint = "cargo install espflash"
  [[area.check]]
  name = "mac only"
  kind = "command"
  any = ["xcrun"]
  hint = "xcode-select --install"
  os = ["macos"]
"#,
    )
    .unwrap()
}

fn area<'a>(r: &'a fusuma_doctor::Report, id: &str) -> &'a fusuma_doctor::AreaReport {
    r.areas.iter().find(|a| a.id == id).unwrap()
}

#[test]
fn the_built_in_checks_are_valid_and_every_target_has_an_area() {
    let c = builtin();
    let ids: Vec<&str> = c.area.iter().map(|a| a.id.as_str()).collect();
    for want in [
        "core",
        "desktop",
        "web",
        "android",
        "ios",
        "linux-phone",
        "esp",
        "embedded",
        "contributing",
    ] {
        assert!(ids.contains(&want), "{want} is an area: {ids:?}");
    }
    assert!(
        c.area
            .iter()
            .all(|a| !a.check.is_empty() && !a.title.is_empty()),
        "an area with nothing to check says nothing"
    );
    assert!(
        c.area
            .iter()
            .flat_map(|a| &a.check)
            .all(|k| !k.hint.is_empty()),
        "every check says what to do"
    );
}

#[test]
fn a_missing_required_piece_makes_the_area_missing_and_an_optional_one_only_warns() {
    let m = machine(Os::Linux, &[]);
    let r = examine(&small(), &m, &[]).unwrap();
    assert_eq!(area(&r, "web").verdict(), Verdict::Missing);
    let m = machine(Os::Linux, &["RustTarget:wasm32-unknown-unknown"]);
    let r = examine(&small(), &m, &[]).unwrap();
    assert_eq!(area(&r, "web").verdict(), Verdict::Warnings);
    let m = machine(
        Os::Linux,
        &["RustTarget:wasm32-unknown-unknown", "Command:wasm-opt"],
    );
    let r = examine(&small(), &m, &[]).unwrap();
    assert_eq!(area(&r, "web").verdict(), Verdict::Ready);
    assert!(r.ok());
}

#[test]
fn an_area_not_named_does_not_fail_the_run_unless_it_is_a_default_one() {
    let m = machine(Os::Linux, &["RustTarget:wasm32-unknown-unknown"]);
    let r = examine(&small(), &m, &[]).unwrap();
    assert_eq!(
        area(&r, "esp").verdict(),
        Verdict::Missing,
        "espflash is missing"
    );
    assert!(r.ok(), "but esp is not a default area");
    let r = examine(&small(), &m, &["esp".to_string()]).unwrap();
    assert!(!r.ok(), "named, it fails the run");
    assert_eq!(r.areas.len(), 1, "and only it is looked at");
}

#[test]
fn a_default_area_with_a_missing_piece_fails_the_run() {
    let r = examine(&small(), &machine(Os::Linux, &[]), &[]).unwrap();
    assert!(!r.ok());
    assert!(summary(&r).starts_with("Not ready: web"), "{}", summary(&r));
}

#[test]
fn an_area_for_another_system_is_not_here_and_never_fails() {
    let r = examine(&small(), &machine(Os::Linux, &[]), &["ios".to_string()]).unwrap();
    let a = area(&r, "ios");
    assert_eq!(a.verdict(), Verdict::NotHere);
    assert!(a.results.is_empty());
    assert!(r.ok(), "an iOS build is not asked of a Linux box");
    let r = examine(&small(), &machine(Os::Macos, &[]), &["ios".to_string()]).unwrap();
    assert_eq!(area(&r, "ios").verdict(), Verdict::Missing);
}

#[test]
fn a_check_for_another_system_is_left_out_of_the_area() {
    let linux = examine(
        &small(),
        &machine(Os::Linux, &["Command:espflash"]),
        &["esp".to_string()],
    )
    .unwrap();
    assert_eq!(area(&linux, "esp").results.len(), 1);
    assert_eq!(area(&linux, "esp").verdict(), Verdict::Ready);
    let mac = examine(
        &small(),
        &machine(Os::Macos, &["Command:espflash"]),
        &["esp".to_string()],
    )
    .unwrap();
    assert_eq!(area(&mac, "esp").results.len(), 2);
    assert_eq!(area(&mac, "esp").verdict(), Verdict::Missing);
}

#[test]
fn any_one_of_the_names_is_enough_and_the_report_says_which() {
    let c = parse(
        r#"
[[area]]
id = "a"
title = "A"
  [[area.check]]
  name = "C compiler"
  kind = "command"
  any = ["cc", "gcc", "clang"]
  hint = "install one"
"#,
    )
    .unwrap();
    let r = examine(&c, &machine(Os::Linux, &["Command:clang"]), &[]).unwrap();
    assert_eq!(area(&r, "a").results[0].found, Found::Yes("clang".into()));
    assert!(render(&r, false).contains("C compiler (clang)"));
}

#[test]
fn an_unknown_area_is_an_error_that_lists_the_known_ones() {
    let e = examine(&small(), &machine(Os::Linux, &[]), &["andriod".to_string()]).unwrap_err();
    assert!(e.contains("andriod") && e.contains("web, ios, esp"), "{e}");
}

#[test]
fn the_text_says_what_to_install_and_marks_optional_pieces() {
    let r = examine(&small(), &machine(Os::Linux, &[]), &[]).unwrap();
    let t = render(&r, false);
    assert!(
        t.contains("✗ target: rustup target add wasm32-unknown-unknown"),
        "{t}"
    );
    assert!(t.contains("! opt (optional): install binaryen"), "{t}");
    assert!(!t.contains('\x1b'), "no colour unless asked");
    assert!(render(&r, true).contains('\x1b'));
}

#[test]
fn a_file_of_checks_is_refused_with_a_sentence_when_it_is_wrong() {
    let two = "[[area]]\nid='a'\ntitle='A'\n[[area]]\nid='a'\ntitle='B'\n";
    assert!(parse(two).unwrap_err().contains("used twice"));
    let none =
        "[[area]]\nid='a'\ntitle='A'\n[[area.check]]\nname='x'\nkind='command'\nany=[]\nhint='h'\n";
    assert!(parse(none).unwrap_err().contains("at least one"));
    let os = "[[area]]\nid='a'\ntitle='A'\nos=['amiga']\n";
    assert!(parse(os).unwrap_err().contains("amiga"));
    let typo = "[[area]]\nid='a'\ntitle='A'\nlevle='x'\n";
    assert!(
        parse(typo).is_err(),
        "an unknown key is an error, not ignored"
    );
}

#[test]
fn a_file_adds_areas_and_an_area_of_the_same_id_is_replaced() {
    let extra =
        parse("[[area]]\nid='web'\ntitle='My web'\n[[area]]\nid='mine'\ntitle='Mine'\n").unwrap();
    let m = small().merged(extra);
    assert_eq!(
        m.area.iter().find(|a| a.id == "web").unwrap().title,
        "My web"
    );
    assert!(m.area.iter().any(|a| a.id == "mine"));
    assert_eq!(m.area.len(), 4);
}

#[test]
fn a_target_is_listed_only_as_a_whole_line() {
    let out = "aarch64-apple-darwin\nwasm32-unknown-unknown\n";
    assert!(target_listed(out, "wasm32-unknown-unknown"));
    assert!(!target_listed(out, "wasm32"));
    assert!(!target_listed(out, "aarch64-apple"));
}

#[test]
fn a_toolchain_name_does_not_match_a_dated_one() {
    let out =
        "stable-aarch64-apple-darwin (default)\nnightly-2026-09-15-aarch64-apple-darwin\nesp\n";
    assert!(
        !toolchain_listed(out, "nightly"),
        "only a dated nightly is there"
    );
    assert!(toolchain_listed(out, "nightly-2026-09-15"));
    assert!(toolchain_listed(out, "stable"));
    assert!(toolchain_listed(out, "esp"));
    assert!(toolchain_listed(
        "nightly-x86_64-unknown-linux-gnu\n",
        "nightly"
    ));
}

#[test]
fn a_path_expands_the_home_and_variables_and_an_unset_one_matches_nothing() {
    let vars = |n: &str| (n == "ANDROID_HOME").then(|| "/sdk".to_string());
    assert_eq!(
        expand("$ANDROID_HOME/ndk", &vars, None).as_deref(),
        Some("/sdk/ndk")
    );
    assert_eq!(
        expand("~/Android/Sdk", &vars, Some("/home/me")).as_deref(),
        Some("/home/me/Android/Sdk")
    );
    assert_eq!(
        expand("$NOPE/ndk", &vars, None),
        None,
        "an unset variable is not an empty path"
    );
    assert_eq!(expand("~/x", &vars, None), None, "no home, no ~");
    assert_eq!(expand("/a$/b", &vars, None).as_deref(), Some("/a$/b"));
}

#[test]
fn a_finding_keeps_its_level() {
    let f = Finding {
        name: "x".into(),
        found: Found::No,
        level: Level::Optional,
        hint: "h".into(),
    };
    assert_eq!(f.level, Level::Optional);
}

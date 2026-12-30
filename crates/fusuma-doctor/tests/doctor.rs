#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The doctor against made-up machines.

use fusuma_doctor::{
    Checks, Finding, Found, Kind, Level, Os, Probe, Verdict, at_least, builtin, examine, expand,
    fixes, json, parse, parse_version, phone_host_fact, render, summary, target_listed,
    toolchain_listed,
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
    fn version(&self, program: &str) -> Option<String> {
        self.has.iter().find_map(|k| {
            k.strip_prefix(&format!("Version:{program}="))
                .map(str::to_string)
        })
    }
}

#[test]
fn unversioned_checks_do_not_execute_version_commands() {
    struct NoCommands;
    impl Probe for NoCommands {
        fn os(&self) -> Os {
            Os::Linux
        }
        fn has(&self, _: Kind, _: &str) -> bool {
            true
        }
        fn version(&self, _: &str) -> Option<String> {
            panic!("unversioned observation must not execute a command")
        }
    }
    let selected = vec!["librem5-phosh-session".to_string()];
    assert!(examine(&builtin(), &NoCommands, &selected).unwrap().ok());
}

#[test]
fn librem5_phosh_host_indicators_fail_closed_without_claiming_acceptance() {
    let pure = "NAME=PureOS\nID=pureos\n";
    let model = "Purism Librem 5\0";
    let fact = |which, os, device, desktop, session, socket| {
        phone_host_fact(which, os, device, desktop, session, socket)
    };
    for id in ["pureos", "librem5", "phosh-wayland"] {
        assert!(fact(id, pure, model, "Phosh:GNOME", "wayland", true));
    }
    assert!(!fact(
        "pureos",
        "ID=debian\nID_LIKE=pureos",
        model,
        "Phosh",
        "wayland",
        true
    ));
    assert!(!fact(
        "pureos",
        "ID=pureos\nID=debian",
        model,
        "Phosh",
        "wayland",
        true
    ));
    assert!(!fact(
        "librem5",
        pure,
        "Purism Librem 14",
        "Phosh",
        "wayland",
        true
    ));
    assert!(!fact(
        "librem5",
        pure,
        "Purism Librem 5 fake",
        "Phosh",
        "wayland",
        true
    ));
    assert!(!fact("phosh-wayland", pure, model, "Sway", "wayland", true));
    assert!(!fact("phosh-wayland", pure, model, "Phosh", "x11", true));
    assert!(!fact(
        "phosh-wayland",
        pure,
        model,
        "Phosh",
        "wayland",
        false
    ));
    assert!(!fact("unknown", pure, model, "Phosh", "wayland", true));
    let selected = vec!["librem5-phosh-session".to_string()];
    let all = [
        "HostFact:pureos",
        "HostFact:librem5",
        "HostFact:phosh-wayland",
        "HostFact:process-aarch64",
    ];
    assert!(
        examine(&builtin(), &machine(Os::Linux, &all), &selected)
            .unwrap()
            .ok()
    );
    for missing in 0..all.len() {
        let present: Vec<&str> = all
            .iter()
            .enumerate()
            .filter_map(|(i, v)| (i != missing).then_some(*v))
            .collect();
        assert!(
            !examine(&builtin(), &machine(Os::Linux, &present), &selected)
                .unwrap()
                .ok()
        );
    }
    assert!(
        !examine(&builtin(), &machine(Os::Macos, &all), &selected)
            .unwrap()
            .ok()
    );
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
        "ubuntu-touch",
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
    assert!(
        summary(&r).starts_with("Not ready on this host: web"),
        "{}",
        summary(&r)
    );
}

#[test]
fn explicitly_requested_area_for_another_system_fails_closed() {
    let r = examine(&small(), &machine(Os::Linux, &[]), &["ios".to_string()]).unwrap();
    let a = area(&r, "ios");
    assert_eq!(a.verdict(), Verdict::NotHere);
    assert!(a.results.is_empty());
    assert!(
        !r.ok(),
        "an explicitly requested iOS build cannot run on a Linux box"
    );
    assert!(json(&r).contains("\"device_verified\":false"));
    let all = examine(
        &small(),
        &machine(Os::Linux, &["RustTarget:wasm32-unknown-unknown"]),
        &[],
    )
    .unwrap();
    assert!(all.ok(), "an unselected incompatible area is not enforced");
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
        fix: None,
    };
    assert_eq!(f.level, Level::Optional);
}

fn with_fix() -> Checks {
    parse(
        r#"
[[area]]
id = "a"
title = "A"
  [[area.check]]
  name = "rustc"
  kind = "command"
  any = ["rustc"]
  min = "1.90.0"
  hint = "update"
  fix = "rustup update stable"
  [[area.check]]
  name = "other"
  kind = "command"
  any = ["other"]
  hint = "h"
  fix = "rustup update stable"
  [[area.check]]
  name = "quote"
  kind = "command"
  any = ["q"]
  hint = "say \"hi\"\nnow"
"#,
    )
    .unwrap()
}

#[test]
fn versions_are_read_from_what_a_tool_prints_and_compared_part_by_part() {
    assert_eq!(
        parse_version("rustc 1.90.0 (abc 2026-01-01)"),
        Some(vec![1, 90, 0])
    );
    assert_eq!(parse_version("cargo-ndk 3.5"), Some(vec![3, 5]));
    assert_eq!(parse_version("v2.1.0-beta"), Some(vec![2, 1, 0]));
    assert_eq!(
        parse_version("built 2026-01-01"),
        None,
        "a date is not a version"
    );
    assert!(at_least("rustc 1.90.0", "1.90.0"));
    assert!(
        at_least("rustc 1.100.0", "1.90.0"),
        "100 is more than 90, not less"
    );
    assert!(!at_least("rustc 1.89.9", "1.90.0"));
    assert!(at_least("tool 2.0", "1.99.9"));
    assert!(at_least("tool 1.2", "1.2.0"), "a missing part is 0");
    assert!(!at_least("no number", "1.0"));
}

#[test]
fn a_program_that_is_too_old_counts_as_missing_and_says_which_version() {
    let m = machine(
        Os::Linux,
        &["Command:rustc", "Version:rustc=rustc 1.80.1 (x)"],
    );
    let r = examine(&with_fix(), &m, &["a".to_string()]).unwrap();
    assert!(
        matches!(&area(&r, "a").results[0].found, Found::Old(v) if v.contains("1.80.1") && v.contains("1.90.0"))
    );
    assert_eq!(area(&r, "a").verdict(), Verdict::Missing);
    assert!(render(&r, false).contains("rustc is too old"));
    let m = machine(
        Os::Linux,
        &["Command:rustc", "Version:rustc=rustc 1.91.0 (x)"],
    );
    let r = examine(&with_fix(), &m, &["a".to_string()]).unwrap();
    assert_eq!(area(&r, "a").results[0].found, Found::Yes("rustc".into()));
    let m = machine(Os::Linux, &["Command:rustc"]);
    let r = examine(&with_fix(), &m, &["a".to_string()]).unwrap();
    assert!(
        matches!(&area(&r, "a").results[0].found, Found::Old(v) if v.contains("unknown")),
        "unreadable is not good enough"
    );
}

#[test]
fn min_is_refused_for_a_thing_that_is_not_a_program_or_not_a_version() {
    let bad = "[[area]]\nid='a'\ntitle='A'\n[[area.check]]\nname='x'\nkind='env'\nany=['X']\nhint='h'\nmin='1.0'\n";
    assert!(parse(bad).unwrap_err().contains("only for a command"));
    let bad = "[[area]]\nid='a'\ntitle='A'\n[[area.check]]\nname='x'\nkind='command'\nany=['x']\nhint='h'\nmin='new'\n";
    assert!(parse(bad).unwrap_err().contains("version"));
}

#[test]
fn fix_lists_each_command_once_for_what_is_missing_only() {
    let m = machine(Os::Linux, &["Command:rustc", "Version:rustc=rustc 1.80.0"]);
    let r = examine(&with_fix(), &m, &["a".to_string()]).unwrap();
    let f = fixes(&r);
    assert_eq!(f.len(), 1, "rustc and other share one command: {f:?}");
    assert_eq!(
        f[0],
        (
            "a".to_string(),
            "rustc".to_string(),
            "rustup update stable".to_string()
        )
    );
    let m = machine(
        Os::Linux,
        &[
            "Command:rustc",
            "Version:rustc=rustc 1.95.0",
            "Command:other",
            "Command:q",
        ],
    );
    assert!(
        fixes(&examine(&with_fix(), &m, &["a".to_string()]).unwrap()).is_empty(),
        "nothing missing, nothing to run"
    );
}

#[test]
fn json_escapes_text_and_says_status_level_and_fix() {
    let m = machine(Os::Linux, &["Command:rustc", "Version:rustc=rustc 1.95.0"]);
    let j = json(&examine(&with_fix(), &m, &["a".to_string()]).unwrap());
    assert!(j.starts_with("{\"os\":\"linux\",\"ok\":false"), "{j}");
    assert!(j.contains("\"status\":\"found\""));
    assert!(j.contains("\"status\":\"missing\",\"level\":\"required\",\"hint\":\"h\",\"fix\":\"rustup update stable\""), "{j}");
    assert!(
        j.contains("say \\\"hi\\\"\\nnow"),
        "quotes and newlines are escaped: {j}"
    );
    assert!(j.contains("\"fix\":null"));
    assert!(j.contains("\"scope\":\"prerequisite-presence-only\""));
    assert!(j.contains("\"build_verified\":false"));
    assert!(j.contains("\"runtime_verified\":false"));
    assert!(j.contains("\"device_verified\":false"));
    assert_eq!(j.matches('{').count(), j.matches('}').count());
}

#[test]
fn mobile_areas_are_distinct_and_named_incompatible_hosts_fail() {
    let c = builtin();
    let mac = machine(Os::Macos, &[]);
    for id in ["linux-phone", "ubuntu-touch"] {
        let r = examine(&c, &mac, &[id.into()]).unwrap();
        assert_eq!(area(&r, id).verdict(), Verdict::NotHere);
        assert!(!r.ok());
    }
    let linux = machine(Os::Linux, &[]);
    let r = examine(&c, &linux, &["linux-phone".into(), "ubuntu-touch".into()]).unwrap();
    assert_eq!(area(&r, "linux-phone").verdict(), Verdict::Missing);
    assert_eq!(area(&r, "ubuntu-touch").verdict(), Verdict::Missing);
    assert!(
        area(&r, "ubuntu-touch")
            .results
            .iter()
            .any(|c| c.name == "Clickable")
    );
    assert!(
        !area(&r, "linux-phone")
            .results
            .iter()
            .any(|c| c.name == "Clickable")
    );
}

#[test]
fn android_requires_both_abis_and_does_not_claim_a_verified_device() {
    let m = machine(
        Os::Macos,
        &[
            "Path:$ANDROID_HOME",
            "Path:$ANDROID_HOME/ndk",
            "Path:$ANDROID_HOME/build-tools",
            "Path:$ANDROID_HOME/platforms",
            "Path:~/.android/debug.keystore",
            "Command:cargo-ndk",
            "Command:nu",
            "Command:zip",
            "Command:unzip",
            "RustTarget:aarch64-linux-android",
        ],
    );
    let r = examine(&builtin(), &m, &["android".into()]).unwrap();
    let a = area(&r, "android");
    assert_eq!(a.verdict(), Verdict::Missing);
    assert!(
        a.results.iter().any(|f| f.name == "x86_64 target"
            && f.found == Found::No
            && f.level == Level::Required)
    );
    assert!(render(&r, false).contains("devices are not verified"));
}

#[test]
fn a_synthetic_ready_click_host_still_does_not_claim_build_or_device() {
    let m = machine(
        Os::Linux,
        &["Command:clickable", "Command:docker", "Command:nu"],
    );
    let r = examine(&builtin(), &m, &["ubuntu-touch".into()]).unwrap();
    assert!(r.ok());
    assert_eq!(area(&r, "ubuntu-touch").verdict(), Verdict::Ready);
    let j = json(&r);
    for key in [
        "\"build_verified\":false",
        "\"runtime_verified\":false",
        "\"device_verified\":false",
    ] {
        assert!(j.contains(key), "{j}");
    }
}

#[test]
fn project_targets_override_user_and_command_overrides_project() {
    use fusuma_doctor::select_targets;
    use std::path::Path;
    let c = builtin();
    let user = Some((Path::new("user.toml"), "targets = ['android']"));
    let project = Some((
        Path::new("project.toml"),
        "targets = ['ios', 'linux-phone']",
    ));
    assert_eq!(
        select_targets(&c, None, None, &[]).unwrap(),
        Vec::<String>::new()
    );
    assert_eq!(select_targets(&c, user, None, &[]).unwrap(), ["android"]);
    assert_eq!(
        select_targets(&c, user, project, &[]).unwrap(),
        ["ios", "linux-phone"]
    );
    assert_eq!(
        select_targets(&c, user, project, &["web".into()]).unwrap(),
        ["web"]
    );
    let selected = select_targets(&c, user, project, &[]).unwrap();
    let report = examine(&c, &machine(Os::Linux, &[]), &selected).unwrap();
    assert!(
        !report.ok(),
        "an iOS target on Linux must fail rather than be skipped"
    );
    assert_eq!(area(&report, "ios").verdict(), Verdict::NotHere);
}

#[test]
fn invalid_target_layers_are_named_and_never_ignored_even_when_overridden() {
    use fusuma_doctor::select_targets;
    use std::path::Path;
    let c = builtin();
    for input in [
        "targets = []",
        "targets = ['typo']",
        "targets = ['ios', 'ios']",
        "target = ['ios']",
        "targets = ['ios']\nextra = true",
        "targets = 4",
    ] {
        let error = select_targets(
            &c,
            None,
            Some((Path::new("app/.fusuma/targets.toml"), input)),
            &["web".into()],
        )
        .unwrap_err();
        assert!(error.contains("app/.fusuma/targets.toml"), "{error}");
    }
    let unknown = select_targets(&c, None, None, &["missing".into()]).unwrap();
    assert!(examine(&c, &machine(Os::Linux, &[]), &unknown).is_err());
}

//! The component catalog is held to the code (needs feature `ui-data`).
#![cfg(feature = "ui-data")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::format_push_string)]
//! The component catalog (`design/components.toml`) is the written spec of every component, and the code is held to it:
//!
//! - every function `fusuma::reactive` exports is in the catalog (or is a listed helper), and the catalog names nothing
//!   that is not exported, so a component cannot be added without being described;
//! - every token a component names exists in the token files of both systems, so the spec cannot name a colour the design
//!   does not have;
//! - every component says which page of the gallery shows it, and that page exists and draws it;
//! - `design/components.json` and `design/spec/components.md` are made from the catalog and fail the test when stale
//!   (`FUSUMA_DESIGN_WRITE=1` or `nu scripts/design.nu components` writes them).

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    std::fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

struct Component {
    name: String,
    group: String,
    kind: String,
    page: String,
    tokens: Vec<String>,
    look: String,
    sketch: String,
    states: Vec<String>,
}

/// The ways `design/build.js` draws a component.
const SKETCHES: [&str; 7] = [
    "button", "item", "surface", "tone", "field", "control", "track",
];

fn catalog() -> (Vec<Component>, Vec<String>) {
    let doc: toml::Table = read("design/components.toml").parse().unwrap();
    let strings = |v: Option<&toml::Value>| -> Vec<String> {
        v.and_then(toml::Value::as_array)
            .map(|a| a.iter().map(|x| x.as_str().unwrap().to_owned()).collect())
            .unwrap_or_default()
    };
    let field = |t: &toml::Value, k: &str| {
        t.get(k)
            .and_then(toml::Value::as_str)
            .unwrap_or_else(|| panic!("{k} missing"))
            .to_owned()
    };
    let list = doc["component"].as_array().unwrap();
    let components = list
        .iter()
        .map(|c| Component {
            name: field(c, "name"),
            group: field(c, "group"),
            kind: field(c, "kind"),
            page: field(c, "page"),
            tokens: strings(c.get("tokens")),
            look: field(c, "look"),
            sketch: c
                .get("sketch")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_owned(),
            states: strings(c.get("states")),
        })
        .collect();
    (components, strings(doc.get("helpers")))
}

/// The lower-case names of the `pub use` lists of `reactive/mod.rs`: the functions, which are what a view calls.
fn exported() -> BTreeSet<String> {
    let src = read("crates/fusuma/src/reactive/mod.rs");
    let mut out = BTreeSet::new();
    for item in src.split("pub use ").skip(1) {
        let item = item.split(';').next().unwrap();
        let names = item.split_once("::").map_or(item, |(_, rest)| rest);
        for n in names
            .trim_matches(|c: char| c == '{' || c == '}' || c.is_whitespace())
            .split(',')
        {
            let n = n.trim();
            if n.chars().next().is_some_and(|c| c.is_ascii_lowercase()) && !n.contains("::") {
                out.insert(n.to_owned());
            }
        }
    }
    out
}

/// The token names of a system, as `group/name`.
fn tokens(system: &str) -> BTreeSet<String> {
    fn walk(v: &serde_json_like::Node, prefix: &str, out: &mut BTreeSet<String>) {
        for (k, child) in &v.0 {
            let name = if prefix.is_empty() {
                k.clone()
            } else {
                format!("{prefix}/{k}")
            };
            if child.0.iter().any(|(key, _)| key == "$value") {
                out.insert(name);
            } else {
                walk(child, &name, out);
            }
        }
    }
    let text = read(&format!("design/tokens/{system}/{system}.tokens.json"));
    let mut out = BTreeSet::new();
    walk(&serde_json_like::parse(&text), "", &mut out);
    out
}

/// Just enough JSON to read the nesting of a token file: objects keep their keys in order, anything else is a leaf.
mod serde_json_like {
    pub struct Node(pub Vec<(String, Node)>);

    pub fn parse(text: &str) -> Node {
        let b = text.as_bytes();
        let mut i = 0;
        value(b, &mut i)
    }

    fn ws(b: &[u8], i: &mut usize) {
        while b[*i].is_ascii_whitespace() {
            *i += 1;
        }
    }

    fn string(b: &[u8], i: &mut usize) -> String {
        *i += 1;
        let start = *i;
        while b[*i] != b'"' {
            if b[*i] == b'\\' {
                *i += 1;
            }
            *i += 1;
        }
        let s = String::from_utf8_lossy(&b[start..*i]).into_owned();
        *i += 1;
        s
    }

    fn value(b: &[u8], i: &mut usize) -> Node {
        ws(b, i);
        match b[*i] {
            b'{' => {
                *i += 1;
                let mut out = Vec::new();
                loop {
                    ws(b, i);
                    if b[*i] == b'}' {
                        *i += 1;
                        break;
                    }
                    if b[*i] == b',' {
                        *i += 1;
                        continue;
                    }
                    let key = string(b, i);
                    ws(b, i);
                    *i += 1; // the colon
                    out.push((key, value(b, i)));
                }
                Node(out)
            }
            b'"' => {
                string(b, i);
                Node(Vec::new())
            }
            _ => {
                while !matches!(b[*i], b',' | b'}' | b']') {
                    *i += 1;
                }
                Node(Vec::new())
            }
        }
    }
}

/// The pages of the gallery: the variants of `pub enum Page`.
fn pages() -> BTreeSet<String> {
    let src = read("examples/gallery/src/lib.rs");
    let body = src
        .split("pub enum Page {")
        .nth(1)
        .unwrap()
        .split("\n}")
        .next()
        .unwrap();
    body.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with("//") && !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.trim_end_matches(',').to_owned())
        .collect()
}

#[test]
fn every_exported_function_is_a_described_component_or_a_listed_helper() {
    let (components, helpers) = catalog();
    let names: BTreeSet<_> = components.iter().map(|c| c.name.clone()).collect();
    assert_eq!(names.len(), components.len(), "a component is listed twice");
    let exported = exported();
    let missing: Vec<_> = exported
        .iter()
        .filter(|n| !names.contains(*n) && !helpers.contains(n))
        .collect();
    assert!(
        missing.is_empty(),
        "exported but not in design/components.toml (add a component or a helper): {missing:?}"
    );
    let gone: Vec<_> = names
        .iter()
        .chain(helpers.iter())
        .filter(|n| !exported.contains(*n))
        .collect();
    assert!(
        gone.is_empty(),
        "in design/components.toml but not exported by fusuma::reactive: {gone:?}"
    );
}

#[test]
fn a_component_names_only_tokens_the_design_has_and_a_page_that_draws_it() {
    let (components, _) = catalog();
    let systems = ["fusuma", "cyberdeck", "glass", "material3"].map(|s| (s, tokens(s)));
    let pages = pages();
    let gallery = format!(
        "{}{}{}",
        read("examples/gallery/src/pages.rs"),
        read("examples/gallery/src/lib.rs"),
        read("examples/gallery/src/code.rs")
    );
    let mut problems = Vec::new();
    for c in &components {
        for t in &c.tokens {
            for (s, have) in &systems {
                if !have.contains(t) {
                    problems.push(format!("{}: token {t} is not in {s}", c.name));
                }
            }
        }
        if !pages.contains(&c.page) {
            problems.push(format!("{}: the gallery has no page {}", c.name, c.page));
        }
        if !["drawn", "layout", "behaviour"].contains(&c.kind.as_str()) {
            problems.push(format!(
                "{}: kind {} is not drawn, layout or behaviour",
                c.name, c.kind
            ));
        }
        if !c.sketch.is_empty() {
            if c.kind != "drawn" {
                problems.push(format!("{}: only a drawn component has a sketch", c.name));
            }
            if !SKETCHES.contains(&c.sketch.as_str()) {
                problems.push(format!("{}: the sheet has no sketch {}", c.name, c.sketch));
            }
            if c.states.is_empty() {
                problems.push(format!("{}: a sketch needs its states", c.name));
            }
        } else if !c.states.is_empty() {
            problems.push(format!("{}: states without a sketch", c.name));
        }
        if c.look.trim().is_empty() {
            problems.push(format!("{}: no look", c.name));
        }
        // A drawn component is shown by the gallery, so what the spec says can be looked at.
        if c.kind == "drawn" && !called(&gallery, &c.name) {
            problems.push(format!("{}: the gallery never calls it", c.name));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Whether `src` calls the function `name` (the whole name, not the end of a longer one).
fn called(src: &str, name: &str) -> bool {
    let call = format!("{name}(");
    src.match_indices(&call).any(|(i, _)| {
        !src[..i]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
    })
}

fn json(components: &[Component]) -> String {
    let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let mut o = String::from("{\n  \"components\": [\n");
    for (i, c) in components.iter().enumerate() {
        let tokens: Vec<_> = c.tokens.iter().map(|t| format!("\"{}\"", esc(t))).collect();
        let _ = writeln!(
            o,
            "    {{\"name\": \"{}\", \"group\": \"{}\", \"kind\": \"{}\", \"page\": \"{}\", \"tokens\": [{}], \"sketch\": \"{}\", \"states\": [{}], \"look\": \"{}\"}}{}",
            esc(&c.name),
            esc(&c.group),
            c.kind,
            c.page,
            tokens.join(", "),
            c.sketch,
            c.states
                .iter()
                .map(|t| format!("\"{t}\""))
                .collect::<Vec<_>>()
                .join(", "),
            esc(&c.look),
            if i + 1 < components.len() { "," } else { "" }
        );
    }
    o.push_str("  ]\n}\n");
    o
}

fn spec(components: &[Component]) -> String {
    let mut o = String::from(
        "# Component spec\n\nMade from `design/components.toml` by the test `design_catalog`; do not edit. Every component the toolkit exports is here, with the \
         tokens it paints with (the same names as in `design/tokens`) and the gallery page that shows it. The values of the tokens are in the spec of \
         each system.\n",
    );
    let mut groups: Vec<&str> = Vec::new();
    for c in components {
        if !groups.contains(&c.group.as_str()) {
            groups.push(&c.group);
        }
    }
    for g in groups {
        let _ = write!(
            o,
            "\n## {g}\n\n| component | look | states | tokens | page |\n| --- | --- | --- | --- | --- |\n"
        );
        for c in components.iter().filter(|c| c.group == g) {
            let tokens = if c.tokens.is_empty() {
                "-".to_owned()
            } else {
                c.tokens
                    .iter()
                    .map(|t| format!("`{t}`"))
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            let _ = writeln!(
                o,
                "| `{}` | {} | {} | {} | {} |",
                c.name,
                c.look.replace('|', "\\|"),
                if c.states.is_empty() {
                    "-".to_owned()
                } else {
                    c.states.join(", ")
                },
                tokens,
                c.page
            );
        }
    }
    o
}

#[test]
fn the_component_files_are_what_the_catalog_says() {
    let (components, _) = catalog();
    let write = std::env::var("FUSUMA_DESIGN_WRITE").is_ok();
    let mut stale = Vec::new();
    for (path, text) in [
        ("design/components.json", json(&components)),
        ("design/spec/components.md", spec(&components)),
    ] {
        let full = root().join(path);
        if write {
            std::fs::write(&full, &text).unwrap();
        } else if std::fs::read_to_string(&full).ok().as_deref() != Some(text.as_str()) {
            stale.push(path);
        }
    }
    assert!(
        stale.is_empty(),
        "stale: run `nu scripts/design.nu components`: {stale:?}"
    );
}

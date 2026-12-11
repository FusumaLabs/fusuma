//! Reads the code the gallery shows under its pages and writes it as tables of `&'static str` (`$OUT_DIR/code_gen.rs`).
//!
//! Two kinds of text come out of it:
//!
//! * the **usage** of a part of a page: the body of a function of `src/snippets.rs` between `// snippet: <page> / <part>` and
//!   `// end snippet`. The functions are real code that is compiled with the gallery (and built into a tree by a test), so an
//!   example cannot rot: when the API changes, the build stops;
//! * the **source** of the widgets the part uses: the items of `crates/fusuma/src/reactive` (and the vector boxes and the charts) named in the snippet's
//!   `// uses: a, b` line, with their doc comments left out.
//!
//! Done here, and not when the gallery runs, so that the gallery (`no_std`, no allocator) only holds finished `&'static str`
//! and a chip that leaves the `code` feature off carries none of it.

// Writing to a `String` cannot fail, and a build script that cannot read its inputs should stop with a message.
#![allow(clippy::unwrap_used)]

use std::fmt::Write as _;
use std::path::PathBuf;

/// How many tabs a snippet has at most: its usage and five sources (the gallery has a chip for each).
const MAX_TABS: usize = 6;

fn main() {
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets it"));
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets it"));
    let out = out_dir.join("code_gen.rs");
    let snippets = manifest.join("src/snippets.rs");
    // Where the widgets the snippets name are written: the reactive layer, the vector boxes and the charts.
    let dirs = [
        manifest.join("../../crates/fusuma/src/reactive"),
        manifest.join("../../crates/fusuma/src"),
        manifest.join("../../crates/fusuma-charts/src"),
    ];
    println!("cargo:rerun-if-changed={}", snippets.display());
    for dir in &dirs {
        println!("cargo:rerun-if-changed={}", dir.display());
    }
    println!("cargo:rerun-if-changed=build.rs");

    let text = std::fs::read_to_string(&snippets).expect("src/snippets.rs is there");
    let sources = read_sources(&dirs);
    let found = parse(&text);
    let mut table = String::new();
    writeln!(
        table,
        "/// Every snippet, in the order of `src/snippets.rs`."
    )
    .unwrap();
    writeln!(table, "pub static SNIPS: [Snip; {}] = [", found.len()).unwrap();
    let mut names = Vec::new();
    for s in &found {
        let mut tabs = vec!["Usage".to_string()];
        let mut texts = vec![s.usage.clone()];
        for used in &s.uses {
            let item = implementation(&sources, used).unwrap_or_else(|| {
                panic!(
                    "snippet `{}`: `{used}` is not an item of the widget sources",
                    s.title()
                )
            });
            tabs.push(used.clone());
            texts.push(item);
        }
        assert!(
            tabs.len() <= MAX_TABS,
            "snippet `{}` has {} tabs, and the gallery has room for {MAX_TABS}",
            s.title(),
            tabs.len()
        );
        writeln!(table, "    Snip {{").unwrap();
        writeln!(table, "        page: {},", lit(&s.page)).unwrap();
        writeln!(table, "        part: {},", lit(&s.part)).unwrap();
        writeln!(
            table,
            "        tabs: &[{}],",
            tabs.iter().map(|t| lit(t)).collect::<Vec<_>>().join(", ")
        )
        .unwrap();
        writeln!(
            table,
            "        texts: &[{}],",
            texts.iter().map(|t| lit(t)).collect::<Vec<_>>().join(", ")
        )
        .unwrap();
        writeln!(table, "    }},").unwrap();
        names.push(s.function.clone());
    }
    writeln!(table, "];").unwrap();
    std::fs::write(out, table).expect("OUT_DIR is writable");

    // A test for each snippet function: it builds into a tree of its own.
    let mut tests = String::new();
    writeln!(tests, "mod builds {{").unwrap();
    writeln!(tests, "    use super::*;").unwrap();
    for name in &names {
        writeln!(
            tests,
            "    #[test]\n    fn {name}() {{\n        check(&super::{name}());\n    }}"
        )
        .unwrap();
    }
    writeln!(tests, "}}").unwrap();
    std::fs::write(out_dir.join("snippet_tests.rs"), tests).expect("OUT_DIR is writable");
}

/// A raw string literal of `s`.
fn lit(s: &str) -> String {
    assert!(!s.contains("\"####"), "text that would end the literal");
    format!("r####\"{s}\"####")
}

struct Found {
    page: String,
    part: String,
    function: String,
    uses: Vec<String>,
    usage: String,
}

impl Found {
    fn title(&self) -> String {
        if self.part.is_empty() {
            self.page.clone()
        } else {
            format!("{} / {}", self.page, self.part)
        }
    }
}

/// The snippets of the text of `src/snippets.rs`.
fn parse(text: &str) -> Vec<Found> {
    let lines: Vec<&str> = text.lines().collect();
    let mut found = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let Some(title) = lines[i].trim().strip_prefix("// snippet:") else {
            i += 1;
            continue;
        };
        let (page, part) = match title.split_once(" / ") {
            Some((p, q)) => (p.trim(), q.trim()),
            None => (title.trim(), ""),
        };
        let mut uses = Vec::new();
        let mut j = i + 1;
        while let Some(rest) = lines.get(j).and_then(|l| l.trim().strip_prefix("// uses:")) {
            uses.extend(
                rest.split(',')
                    .map(|u| u.trim().to_string())
                    .filter(|u| !u.is_empty()),
            );
            j += 1;
        }
        let end = (j..lines.len())
            .find(|&k| lines[k].trim() == "// end snippet")
            .unwrap_or_else(|| panic!("snippet `{title}` has no `// end snippet`"));
        let block = &lines[j..end];
        // The function: its signature line, the body, the closing brace.
        let head = block
            .first()
            .unwrap_or_else(|| panic!("snippet `{title}` is empty"));
        let function = head
            .trim()
            .strip_prefix("fn ")
            .and_then(|r| r.split(['(', '<']).next())
            .unwrap_or_else(|| panic!("snippet `{title}` must be one function"))
            .to_string();
        assert!(
            block.last().is_some_and(|l| l.trim_end() == "}"),
            "snippet `{title}`: the function must end in a `}}` at the start of a line"
        );
        let body = &block[1..block.len() - 1];
        found.push(Found {
            page: page.to_string(),
            part: part.to_string(),
            function,
            uses,
            usage: dedent(body),
        });
        i = end + 1;
    }
    found
}

/// The lines without the indent they all share and without empty lines at the ends.
fn dedent(lines: &[&str]) -> String {
    let indent = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    let cut: Vec<&str> = lines
        .iter()
        .map(|l| {
            if l.len() >= indent {
                &l[indent..]
            } else {
                l.trim_start()
            }
        })
        .collect();
    cut.join("\n").trim_matches('\n').to_string()
}

/// The text of every file of `dirs` that ends in `.rs` (the files of the directories, not of their subdirectories).
fn read_sources(dirs: &[PathBuf]) -> Vec<String> {
    let mut all = Vec::new();
    for dir in dirs {
        for entry in std::fs::read_dir(dir).expect("the widget sources are there") {
            let path = entry.expect("a directory entry").path();
            if path.extension().is_some_and(|e| e == "rs") {
                all.push(std::fs::read_to_string(&path).expect("a readable source"));
            }
        }
    }
    all.sort();
    all
}

/// The items at the start of a line (`pub fn name`, `pub struct Name`, `impl .. for Name`) that `name` stands for, joined by
/// a blank line, as written but for the doc comments: `name` of a function finds the function, `Name` of a type finds the
/// type and every `impl` of it.
fn implementation(sources: &[String], name: &str) -> Option<String> {
    let mut items = Vec::new();
    for source in sources {
        let lines: Vec<&str> = source.lines().collect();
        let mut i = 0;
        while i < lines.len() {
            let line = lines[i];
            if !is_header(line) {
                i += 1;
                continue;
            }
            // Where this item ends: on its own line for `;` and `}`, else at the next line that is a lone `}`.
            let end = if line.trim_end().ends_with([';', '}']) && !line.trim_end().ends_with('{') {
                i
            } else {
                match (i + 1..lines.len()).find(|&k| lines[k] == "}") {
                    Some(k) => k,
                    None => break,
                }
            };
            if names(line, name) {
                // The attributes above it, but not the doc comments or `#[must_use]`.
                let mut start = i;
                while start > 0 && is_outer(lines[start - 1]) {
                    start -= 1;
                }
                let mut text: Vec<&str> = lines[start..i]
                    .iter()
                    .copied()
                    .filter(|l| !is_doc(l) && l.trim() != "#[must_use]" && l.trim() != "#[inline]")
                    .collect();
                text.extend(&lines[i..=end]);
                items.push(text.join("\n"));
            }
            i = end + 1;
        }
    }
    (!items.is_empty()).then(|| items.join("\n\n"))
}

fn is_doc(line: &str) -> bool {
    line.trim_start().starts_with("///") || line.trim_start().starts_with("//!")
}

/// A line above an item that belongs to it: an attribute or a comment.
fn is_outer(line: &str) -> bool {
    line.starts_with("#[") || is_doc(line)
}

/// Whether the line starts an item.
fn is_header(line: &str) -> bool {
    const STARTS: [&str; 12] = [
        "pub fn ",
        "pub const fn ",
        "pub struct ",
        "pub enum ",
        "pub trait ",
        "pub type ",
        "fn ",
        "struct ",
        "enum ",
        "impl",
        "pub(crate) fn ",
        "pub(crate) struct ",
    ];
    STARTS.iter().any(|s| line.starts_with(s))
}

/// Whether the header `line` is the item called `name`.
fn names(line: &str, name: &str) -> bool {
    let word = |s: &str| {
        let s = s.trim_start();
        let end = s
            .find(|c: char| !(c.is_alphanumeric() || c == '_'))
            .unwrap_or(s.len());
        s[..end].to_string()
    };
    for kw in ["fn ", "struct ", "enum ", "trait ", "type "] {
        if let Some(at) = line.find(kw) {
            // Only the keyword that starts the item (after `pub`, `const`, ...), not one inside it.
            let before = &line[..at];
            if before
                .split_whitespace()
                .all(|w| w.starts_with("pub") || w == "const" || w == "unsafe")
            {
                return word(&line[at + kw.len()..]) == name;
            }
        }
    }
    // `impl<..> Trait<..> for Name<..>` and `impl<..> Name<..>`: the type is the word after `for`, or after the generics.
    if let Some(rest) = line.strip_prefix("impl") {
        let target = rest.split(" for ").nth(1).map_or_else(
            || {
                let rest = rest.trim_start();
                let rest = if rest.starts_with('<') {
                    skip_generics(rest)
                } else {
                    rest
                };
                word(rest)
            },
            |t| word(t.trim_start_matches(['&', ' '])),
        );
        return target == name;
    }
    false
}

/// `s` after its leading `<..>`.
fn skip_generics(s: &str) -> &str {
    let mut depth = 0;
    for (i, c) in s.char_indices() {
        match c {
            '<' => depth += 1,
            '>' => {
                depth -= 1;
                if depth == 0 {
                    return &s[i + 1..];
                }
            }
            _ => {}
        }
    }
    s
}

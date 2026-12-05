#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Every function that makes a view (or helps one) in `src/reactive` has an example in its documentation, and the examples are
//! run as doctests: a new view function without one fails here, so the reference does not fall behind the code.

use std::fs;
use std::path::Path;

/// Free functions that need no example (none today).
const EXEMPT: [&str; 0] = [];

#[test]
fn every_public_function_of_the_views_has_an_example() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/reactive");
    let mut missing = Vec::new();
    let mut seen = 0;
    for entry in fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            let Some(rest) = line
                .strip_prefix("pub fn ")
                .or_else(|| line.strip_prefix("pub const fn "))
            else {
                continue;
            };
            let name = rest.split(['<', '(']).next().unwrap();
            if EXEMPT.contains(&name) {
                continue;
            }
            seen += 1;
            // The documentation is the run of `///` and `#[..]` lines above.
            let mut j = i;
            let mut documented = false;
            while j > 0 && (lines[j - 1].starts_with("///") || lines[j - 1].starts_with("#[")) {
                j -= 1;
                documented |= lines[j].starts_with("/// # Example");
            }
            if !documented {
                missing.push(format!(
                    "{}: {name}",
                    path.file_name().unwrap().to_string_lossy()
                ));
            }
        }
    }
    assert!(
        seen > 100,
        "only {seen} functions found: the scan is broken"
    );
    assert!(
        missing.is_empty(),
        "no `# Example` in the documentation of: {missing:?}"
    );
}

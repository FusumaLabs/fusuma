//! Keep page layout dimensions in tokens. Intentional fixed-size demonstrations must explain each exception.

/// Calls whose arguments contain pixel dimensions or positions. `Length::Fill` and percentages are deliberately absent:
/// their numbers are weights or percentages, not pixels. An exception is a `// px: reason` on the same or previous line.
const PIXEL_CALLS: &[(&str, usize)] = &[
    ("Length::Fixed(", 0),
    ("Track::fixed(", 0),
    (".padding(", 0),
    (".padding_sides(", 0),
    (".gap(", 0),
    (".set_gap(", 1),
    (".boxed(", 0),
    (".size(", 0),
    (".fill(", 0),
    (".min_size(", 0),
    (".max_size(", 0),
    (".margin(", 0),
    (".margin_sides(", 0),
    (".radius(", 0),
    (".round(", 0),
    (".pin(", 1),
    // These functions have data or a Length first; only the later arguments are pixels.
    ("loading(", 1),
    ("skeleton(", 1),
    ("chart(", 1),
    ("card(", 2),
    ("fusuma::animate(", 1),
    ("fusuma::present(", 1),
];

/// Existing component dimensions awaiting theme tokens (POLISH P7). Each entry pins the line and its exact code so it
/// cannot silently permit a new literal. Remove the entry when its component is migrated.
const COMPONENT_LITERAL_DEBT: &[(usize, &str, &str)] = &[
    (
        241,
        "show(open, column(body).gap(4).padding(4)),",
        "accordion body inset and gap",
    ),
    (243, ".gap(4)", "accordion outer gap"),
    (678, ".padding(6)", "steps circle inset"),
    (
        712,
        ".row(parent, Style::new().gap(6).align(CrossAlign::Center))?;",
        "steps gap",
    ),
    (722, ".height(Length::Fixed(1))", "steps rule thickness"),
    (
        1026,
        "row((star(1), star(2), star(3), star(4), star(5))).gap(2)",
        "rating gap",
    ),
    (
        1069,
        ".width(Length::Fixed(if on { 10 } else { 6 }))",
        "page dots width by state",
    ),
    (
        1070,
        ".height(Length::Fixed(if on { 10 } else { 6 }))",
        "page dots height by state",
    ),
    (
        1091,
        ".row(parent, Style::new().gap(6).align(CrossAlign::Center))?;",
        "page dots gap",
    ),
    (1141, ".gap(8)", "carousel controls gap"),
    (1144, ".gap(8)", "carousel content gap"),
    (1190, ".width(Length::Fixed(10))", "timeline dot width"),
    (1191, ".height(Length::Fixed(10))", "timeline dot height"),
    (
        1229,
        ".row(Some(col), Style::new().gap(8).align(CrossAlign::Stretch))?;",
        "timeline row gap",
    ),
    (1237, ".width(Length::Fixed(2))", "timeline rule width"),
    (
        1241,
        "let texts = cx.tree.column(Some(item), Style::new().gap(2))?;",
        "timeline text gap",
    ),
    (
        1780,
        "sprite(art).boxed(36, 27),",
        "tile artwork bounding box",
    ),
    (1784, ".gap(4)", "tile child gap"),
    (1785, ".padding(8)", "tile inset"),
    (
        1999,
        "row(()).width(Length::Fixed(depth.saturating_mul(16))),",
        "tree item indentation step",
    ),
    (
        2012,
        ".width(Length::Fixed(40))",
        "tree item fold control slot",
    ),
    (2016, ".gap(2)", "tree item gap"),
    (
        2057,
        "row(()).width(Length::Fixed(depth.saturating_mul(16))),",
        "navigation row indentation step",
    ),
    (2064, ".gap(4)", "navigation row gap"),
];

/// Mask strings and comments so examples and labels do not look like Rust calls or dimensions.
fn code_only(line: &str) -> String {
    let mut result = String::with_capacity(line.len());
    let mut string = false;
    let mut escaped = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if !string && c == '/' && chars.peek() == Some(&'/') {
            break;
        }
        if c == '"' && !escaped {
            string = !string;
            result.push(' ');
        } else if string {
            result.push(' ');
        } else {
            result.push(c);
        }
        escaped = string && c == '\\' && !escaped;
    }
    result
}

/// Only a real line comment can grant an exception; text containing `// px:` cannot.
fn annotated(line: &str) -> bool {
    let mut string = false;
    let mut escaped = false;
    let mut chars = line.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if !string && c == '/' && chars.peek().is_some_and(|(_, next)| *next == '/') {
            return line[at..]
                .strip_prefix("// px:")
                .is_some_and(|reason| !reason.trim().is_empty());
        }
        if c == '"' && !escaped {
            string = !string;
        }
        escaped = string && c == '\\' && !escaped;
    }
    false
}

/// A number used in a condition is a comparison value, not the resulting dimension.
fn comparison(bytes: &[u8], start: usize, end: usize) -> bool {
    let before = core::str::from_utf8(&bytes[..start])
        .unwrap_or("")
        .trim_end();
    let after = core::str::from_utf8(&bytes[end..])
        .unwrap_or("")
        .trim_start();
    ["==", "!=", "<=", ">=", "<", ">"]
        .iter()
        .any(|op| before.ends_with(op) || after.starts_with(op))
}

/// Find an unannotated numeric token in a dimension call, including calls split across lines.
fn call_literals(source: &str) -> Vec<(usize, String)> {
    let lines: Vec<_> = source.lines().collect();
    let clean: Vec<_> = lines.iter().map(|line| code_only(line)).collect();
    let mut findings = Vec::new();
    for (start_line, line) in clean.iter().enumerate() {
        for &(call, first_pixel_argument) in PIXEL_CALLS {
            for (at, _) in line.match_indices(call) {
                if call.as_bytes()[0].is_ascii_alphabetic()
                    && at > 0
                    && (line.as_bytes()[at - 1].is_ascii_alphanumeric()
                        || line.as_bytes()[at - 1] == b'_')
                {
                    continue;
                }
                let mut depth = 1_i32;
                let mut argument = 0;
                let mut done = false;
                for (line_no, code) in clean.iter().enumerate().skip(start_line) {
                    let from = if line_no == start_line {
                        at + call.len()
                    } else {
                        0
                    };
                    let bytes = code.as_bytes();
                    let mut i = from;
                    while i < bytes.len() {
                        match bytes[i] {
                            b'(' => depth += 1,
                            b',' if depth == 1 => argument += 1,
                            b')' => {
                                depth -= 1;
                                if depth == 0 {
                                    done = true;
                                    break;
                                }
                            }
                            c if c.is_ascii_digit()
                                && argument >= first_pixel_argument
                                && (i == 0
                                    || !(bytes[i - 1].is_ascii_alphanumeric()
                                        || matches!(bytes[i - 1], b'_' | b'.'))) =>
                            {
                                let start = i;
                                while i + 1 < bytes.len()
                                    && (bytes[i + 1].is_ascii_alphanumeric()
                                        || bytes[i + 1] == b'_')
                                {
                                    i += 1;
                                }
                                let preceding = line_no > 0
                                    && lines[line_no - 1].trim_start().starts_with("// px:")
                                    && annotated(lines[line_no - 1]);
                                if !comparison(bytes, start, i + 1)
                                    && !annotated(lines[line_no])
                                    && !preceding
                                {
                                    findings.push((line_no + 1, lines[line_no].trim().to_owned()));
                                }
                            }
                            _ => {}
                        }
                        i += 1;
                    }
                    if done {
                        break;
                    }
                }
            }
        }
    }
    findings.sort();
    findings.dedup();
    findings
}

/// Follow local bindings referenced in dimension expressions, so assigning a pixel number to a local is not a loophole.
fn unmarked(source: &str) -> Vec<(usize, String)> {
    let mut findings = call_literals(source);
    let lines: Vec<_> = source.lines().collect();
    let clean: Vec<_> = lines.iter().map(|line| code_only(line)).collect();
    let mut dimensions = Vec::new();
    for (line_no, line) in clean.iter().enumerate() {
        for &(call, first) in PIXEL_CALLS {
            for (at, _) in line.match_indices(call) {
                let mut depth = 1_i32;
                let mut argument = 0;
                'call: for (n, code) in clean.iter().enumerate().skip(line_no) {
                    let bytes = code.as_bytes();
                    let mut i = if n == line_no { at + call.len() } else { 0 };
                    while i < bytes.len() {
                        match bytes[i] {
                            b'(' => depth += 1,
                            b',' if depth == 1 => argument += 1,
                            b')' => {
                                depth -= 1;
                                if depth == 0 {
                                    break 'call;
                                }
                            }
                            c if (c.is_ascii_alphabetic() || c == b'_')
                                && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric()) =>
                            {
                                let start = i;
                                while i < bytes.len()
                                    && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_')
                                {
                                    i += 1;
                                }
                                let word = &code[start..i];
                                let path_or_field =
                                    start > 0 && matches!(bytes[start - 1], b'.' | b':');
                                let call_or_path =
                                    i < bytes.len() && matches!(bytes[i], b'(' | b':');
                                if argument >= first
                                    && !path_or_field
                                    && !call_or_path
                                    && !matches!(word, "if" | "else" | "true" | "false")
                                {
                                    dimensions.push(word.to_owned());
                                }
                                continue;
                            }
                            _ => {}
                        }
                        i += 1;
                    }
                }
            }
        }
    }
    for (line_no, code) in clean.iter().enumerate() {
        let Some(binding) = code.trim_start().strip_prefix("let ") else {
            continue;
        };
        let binding = binding.strip_prefix("mut ").unwrap_or(binding);
        let name = binding
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .next()
            .unwrap_or("");
        if !dimensions.iter().any(|d| d == name) || !binding.contains('=') {
            continue;
        }
        let mut synthetic = String::from(".gap(");
        for line in &lines[line_no..] {
            synthetic.push_str(line);
            synthetic.push('\n');
            if code_only(line).contains(';') {
                break;
            }
        }
        synthetic.push(')');
        for (relative, _) in call_literals(&synthetic) {
            let original = line_no + relative - 1;
            if original < lines.len() {
                findings.push((original + 1, lines[original].trim().to_owned()));
            }
        }
    }
    findings.sort();
    findings.dedup();
    findings
}

#[test]
fn gallery_page_pixel_literals_are_explained() {
    let problems = unmarked(include_str!("../src/pages.rs"));
    assert!(
        problems.is_empty(),
        "unmarked pixel literals: {problems:#?}"
    );
}

#[test]
fn regression_theme_aware_composed_components_have_no_pixel_literals() {
    let source = include_str!("../../../crates/fusuma/src/reactive/components.rs");
    for name in [
        "alert",
        "banner",
        "tag",
        "stat_card",
        "empty_state",
        "snackbar",
        "dismissible_alert",
        "code_block",
        "code_view",
        "combobox",
    ] {
        let marker = format!("pub fn {name}");
        let body = source.split_once(&marker).expect("component exists").1;
        let body = body.split_once("\n///").map_or(body, |(body, _)| body);
        let problems = unmarked(body);
        assert!(problems.is_empty(), "{name}: {problems:#?}");
    }
}

#[test]
fn regression_kbd_style_has_no_pixel_literals() {
    let source = include_str!("../../../crates/fusuma/src/reactive/components.rs");
    let body = source
        .split_once("impl Kbd<'_> {")
        .expect("key cap style exists")
        .1;
    let body = body
        .split_once("\nimpl ViewMarker")
        .expect("key cap style ends")
        .0;
    assert!(unmarked(body).is_empty());
}

#[test]
fn regression_navigation_and_table_styles_have_no_pixel_literals() {
    let source = include_str!("../../../crates/fusuma/src/reactive/components.rs");
    for (marker, end) in [
        ("impl<M: Clone> Segmented<'_, M> {", "\n    fn sync"),
        ("impl<M: Clone> Breadcrumbs<'_, M> {", "\n    fn sync"),
        ("    fn cell_style(", "\n    fn sync"),
    ] {
        let body = source.split_once(marker).expect("component style exists").1;
        let style = body.split_once(end).expect("component style ends").0;
        assert!(unmarked(style).is_empty(), "{marker}");
    }
}

#[test]
fn regression_pagination_uses_theme_gap_without_literal_pixels() {
    let source = include_str!("../../../crates/fusuma/src/reactive/components.rs");
    let body = source
        .split_once("impl<M: Clone> Pagination<M> {")
        .expect("pagination exists")
        .1;
    let body = body
        .split_once("\nimpl<M> ViewMarker for Pagination<M>")
        .expect("pagination ends")
        .0;
    assert!(unmarked(body).is_empty());
}

#[test]
fn regression_components_pixel_literals_are_accounted_for() {
    let source = include_str!("../../../crates/fusuma/src/reactive/components.rs");
    let problems = unmarked(source);
    let expected: Vec<_> = COMPONENT_LITERAL_DEBT
        .iter()
        .map(|&(line, code, reason)| {
            assert!(!reason.is_empty(), "line {line} needs a reason");
            (line, code.to_owned())
        })
        .collect();
    assert_eq!(
        problems, expected,
        "component pixel debt changed; migrate it or explicitly account for it"
    );
}

#[test]
fn detector_rejects_an_unmarked_literal_and_accepts_explained_examples() {
    assert_eq!(unmarked("row(()).padding(37);").len(), 1);
    assert_eq!(unmarked("tree.set_gap(node, 37);").len(), 1);
    assert!(unmarked("tree.set_gap(node, theme.spacing.sm);").is_empty());
    assert_eq!(unmarked("sprite(ART).boxed(37, 40);").len(), 1);
    assert_eq!(unmarked("row(()).pin(Pin::TopLeft, 3, 5);").len(), 1);
    assert_eq!(unmarked("row(()).gap(37); // px: ").len(), 1);
    assert_eq!(
        unmarked("let side = 37;\nrow(()).width(Length::Fixed(side));").len(),
        1
    );
    assert_eq!(
        unmarked("let side = 37;\nrow(()).gap(side + look.sm);").len(),
        1
    );
    assert_eq!(
        unmarked("let side = 37;\nrow(()).width(Length::Fixed(\nside + look.sm\n));").len(),
        1
    );
    assert!(unmarked("row(()).padding(37); // px: fixed demonstration").is_empty());
    assert!(unmarked("// px: fixed demonstration\nrow(()).gap(37);").is_empty());
    assert!(unmarked("text(\".padding(37)\"); // .gap(42)").is_empty());
    assert_eq!(
        unmarked("text(\"// px: not a comment\"); row(()).gap(7);").len(),
        1
    );
    assert!(unmarked("row(()).gap(look.sm); row(()).gap(self.1);").is_empty());
    assert!(
        unmarked("let side = if width > 0 { look.sm } else { look.md };\nrow(()).gap(side);")
            .is_empty()
    );
    assert_eq!(
        unmarked("row(()).gap(if width > 0 { 37 } else { look.sm });").len(),
        1
    );
    assert!(unmarked("loading(Length::Fill(1), look.sm);").is_empty());
    assert_eq!(
        unmarked("row(()).gap(4); // px: first\nrow(()).gap(5);").len(),
        1
    );
    assert_eq!(
        unmarked("row(()).height(Length::Fixed(\n  37\n));").len(),
        1
    );
}

//! The semantic tree as HTML with ARIA, for a web page that draws the interface on a canvas: a canvas has no meaning for a
//! screen reader, so the page keeps a hidden, invisible copy of the widgets next to it (real `<button>`, `<input>`, and
//! `role=` elements, laid over the canvas at the widgets' own places so touch exploration finds them), and what a person
//! asks of an element is passed on as an [`Assist`](fusuma_ui::Assist).
//!
//! This module is plain strings, so it runs and is tested on every host. The part that touches the page (patching the
//! elements, listening to its events, moving the focus) is in `examples/showcase-web`.
//!
//! An element carries `data-fid`, the widget's handle: [`widget_of_fid`] turns it back into a [`NodeId`].

use fusuma_render::Rect;
use fusuma_ui::{NodeId, Role, Semantic};

/// A widget as the page needs it, owned: a [`Semantic`] borrows from the tree only while it is visited.
struct Row {
    id: NodeId,
    role: Role,
    name: String,
    accessible_label: String,
    error_message: Option<NodeId>,
    hint: String,
    icon: Option<&'static str>,
    checked: Option<bool>,
    selected: Option<bool>,
    tree_level: Option<u32>,
    expanded: Option<bool>,
    roving_tabstop: bool,
    value: Option<i32>,
    rect: Rect,
    depth: usize,
    disabled: bool,
    focused: bool,
    /// A heading's level, 1 to 6 (worked out from where the headings are).
    level: u8,
    /// Behind a modal dialog: the keyboard and the reader leave it alone.
    inert: bool,
}

impl Row {
    fn of(s: &Semantic<'_>) -> Self {
        Self {
            id: s.id,
            role: s.role,
            name: s.name.to_owned(),
            accessible_label: s.accessible_label.to_owned(),
            error_message: s.error_message,
            hint: s.hint.to_owned(),
            icon: s.icon.map(|i| i.name()),
            checked: s.checked,
            selected: s.selected,
            tree_level: s.level,
            expanded: s.expanded,
            roving_tabstop: false,
            value: s.value,
            rect: s.rect,
            depth: s.depth,
            disabled: s.disabled,
            focused: s.focused,
            level: 2,
            inert: false,
        }
    }
}

/// What the page needs to show for one frame of the interface.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    /// The elements, one per widget, nested the way the tree is (set it as the inner HTML of the hidden container).
    pub html: String,
    /// The widget the keyboard acts on, if any: the page moves the DOM focus to it when this changes.
    pub focus: Option<NodeId>,
    /// The message of a toast that is showing, for a live region that exists all the time (a live region that appears
    /// together with its text is often not announced).
    pub announce: String,
}

/// The handle a `data-fid` attribute holds.
#[must_use]
pub fn widget_of_fid(fid: u32) -> NodeId {
    NodeId::from_raw(fid)
}

/// The page for a tree: `each` visits every widget in reading order (`Tree::semantics`, `App::semantics`).
#[must_use]
pub fn page_of(each: impl FnOnce(&mut dyn FnMut(&Semantic<'_>))) -> Page {
    let mut all: Vec<Row> = Vec::new();
    each(&mut |s| all.push(Row::of(s)));
    name_and_level(&mut all);
    roving_tabstops(&mut all);
    let mut page = Page::default();
    let mut i = 0;
    while i < all.len() {
        i = element(&mut page, &all, i, Role::Group);
    }
    page.focus = all.iter().find(|s| s.focused).map(|s| s.id);
    page.announce = all
        .iter()
        .find(|s| s.role == Role::Toast)
        .map(|s| s.name.clone())
        .unwrap_or_default();
    page
}

/// One DOM tab stop per hierarchy, matching keyboard focus in the native tree.
fn roving_tabstops(all: &mut [Row]) {
    for i in 0..all.len() {
        let member_role = match all[i].role {
            Role::Tree => Role::TreeItem,
            Role::TabList => Role::Tab,
            _ => continue,
        };
        let depth = all[i].depth;
        let mut first = None;
        let mut selected = None;
        let mut focused = None;
        for (j, row) in all.iter().enumerate().skip(i + 1) {
            if row.depth <= depth {
                break;
            }
            if row.depth == depth + 1 && row.role == member_role && !row.disabled {
                first = first.or(Some(j));
                if row.selected == Some(true) {
                    selected = Some(j);
                }
                if row.focused {
                    focused = Some(j);
                }
            }
        }
        if let Some(j) = focused.or(selected).or(first) {
            all[j].roving_tabstop = true;
        }
    }
}

/// What the tree does not say: a heading's level is one more than the number of other depths that hold a heading above it (the
/// shallowest headings are level 1), and a slider or a progress bar with no name of its own is named by the label just before
/// it in the same container, as a person reading would.
fn name_and_level(all: &mut [Row]) {
    let mut depths: Vec<usize> = all
        .iter()
        .filter(|r| r.role == Role::Heading)
        .map(|r| r.depth)
        .collect();
    // While a dialog is open nothing outside it can be reached: not an ancestor of it (it is inside those), not it or what it holds.
    if let Some(m) = all.iter().position(|r| r.role == Role::Dialog) {
        let end = all[m + 1..]
            .iter()
            .position(|c| c.depth <= all[m].depth)
            .map_or(all.len(), |n| m + 1 + n);
        let mut ancestors = Vec::new();
        let mut need = all[m].depth;
        for k in (0..m).rev() {
            if all[k].depth < need {
                ancestors.push(k);
                need = all[k].depth;
            }
        }
        for (k, r) in all.iter_mut().enumerate() {
            r.inert = !(k >= m && k < end) && !ancestors.contains(&k);
        }
    }
    depths.sort_unstable();
    depths.dedup();
    for i in 0..all.len() {
        if all[i].role == Role::Heading {
            let rank = depths.iter().position(|d| *d == all[i].depth).unwrap_or(0);
            all[i].level = u8::try_from((rank + 1).min(6)).unwrap_or(6);
        }
        if matches!(all[i].role, Role::Slider | Role::Progress) && all[i].name.is_empty() {
            let depth = all[i].depth;
            let before = all[..i]
                .iter()
                .rev()
                .take_while(|r| r.depth >= depth)
                .find(|r| r.depth == depth && !matches!(r.role, Role::Spacer));
            if let Some(b) = before
                && matches!(b.role, Role::Label | Role::Heading)
            {
                all[i].name = b.name.clone();
            }
        }
    }
}

/// The text with `& < > "` made safe for HTML content and attribute values.
#[must_use]
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            // A control character has no place in a name; a tab or a newline is a space to a reader.
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// What a container holds, so its role says so (a list of options is a `listbox`, tabs are in a `tablist`).
fn container_role(all: &[Row], i: usize, end: usize) -> Role {
    let depth = all[i].depth + 1;
    all[i + 1..end]
        .iter()
        .filter(|c| c.depth == depth)
        .map(|c| c.role)
        .find(|r| matches!(r, Role::ListItem | Role::Tab))
        .unwrap_or(Role::Group)
}

/// Writes widget `i` and what is inside it; returns the index after its subtree.
fn element(out: &mut Page, all: &[Row], i: usize, parent: Role) -> usize {
    let s = &all[i];
    let end = all[i + 1..]
        .iter()
        .position(|c| c.depth <= s.depth)
        .map_or(all.len(), |n| i + 1 + n);
    if s.role == Role::Spacer {
        return end;
    }
    let inside = if matches!(s.role, Role::Menu | Role::TabList) {
        s.role
    } else {
        container_role(all, i, end)
    };
    let (tag, mut attrs, text) = describe(s, parent, inside);
    if s.inert {
        attrs.push_str(" inert");
    }
    let r = s.rect;
    out.html.push_str(&format!(
        "<{tag} data-fid=\"{}\" style=\"left:{}px;top:{}px;width:{}px;height:{}px\" id=\"fusuma-node-{}\"{attrs}>{}",
        s.id.to_raw(),
        r.x,
        r.y,
        r.w.max(1),
        r.h.max(1),
        s.id.to_raw(),
        escape(&text),
    ));
    let mut j = i + 1;
    while j < end {
        j = element(out, all, j, inside);
    }
    if !is_void(tag) {
        out.html.push_str(&format!("</{tag}>"));
    }
    end
}

fn is_void(tag: &str) -> bool {
    tag == "input"
}

/// The tag, the attributes (each starting with a space) and the text of one widget.
fn describe(s: &Row, parent: Role, inside: Role) -> (&'static str, String, String) {
    let mut a = String::new();
    let mut attr = |k: &str, v: &str| {
        a.push_str(&format!(" {k}=\"{}\"", escape(v)));
    };
    // An icon has no name of its own: its character is a private-use glyph. A button with only an icon is called by it.
    let icon_name = s.icon.map(|n| n.replace('-', " "));
    let name = if s.name.is_empty() {
        icon_name.unwrap_or_default()
    } else {
        s.name.clone()
    };
    let interactive = !s.disabled
        && !matches!(
            s.role,
            Role::Group
                | Role::Tree
                | Role::TabList
                | Role::Spacer
                | Role::Label
                | Role::Heading
                | Role::Paragraph
                | Role::Icon
                | Role::Image
                | Role::Progress
                | Role::Toast
                | Role::ScrollArea
        );
    let tabindex = |a: &mut String| {
        if interactive {
            a.push_str(" tabindex=\"0\"");
        }
    };
    let on = |b: bool| if b { "true" } else { "false" };
    let mut text = String::new();
    if !s.accessible_label.is_empty() {
        if s.role == Role::Label {
            attr(
                "aria-label",
                &super::labelled_static_text(&s.accessible_label, &s.name),
            );
        } else {
            attr("aria-label", &s.accessible_label);
        }
    }
    if let Some(error) = s.error_message {
        attr("aria-invalid", "true");
        let id = format!("fusuma-node-{}", error.to_raw());
        attr("aria-errormessage", &id);
        attr("aria-describedby", &id);
    }
    let tag = match s.role {
        Role::Group | Role::Spacer => {
            match inside {
                Role::ListItem => attr("role", "listbox"),
                Role::Tab => attr("role", "tablist"),
                _ => {}
            }
            "div"
        }
        Role::Tree | Role::TabList => {
            attr(
                "role",
                if s.role == Role::Tree {
                    "tree"
                } else {
                    "tablist"
                },
            );
            if s.role == Role::TabList {
                attr("data-tab-group", "true");
            }
            if !name.is_empty() && s.accessible_label.is_empty() {
                attr("aria-label", &name);
            }
            "div"
        }
        Role::TreeItem => {
            attr("role", "treeitem");
            if let Some(level) = s.tree_level {
                attr("aria-level", &level.to_string());
            }
            if let Some(expanded) = s.expanded {
                attr("aria-expanded", on(expanded));
            }
            if let Some(selected) = s.selected {
                attr("aria-selected", on(selected));
            }
            disabled(&mut a, s);
            a.push_str(if s.roving_tabstop {
                " tabindex=\"0\""
            } else {
                " tabindex=\"-1\""
            });
            text = name;
            "div"
        }
        Role::Label => {
            text = name;
            "span"
        }
        Role::Paragraph => {
            text = name;
            "p"
        }
        Role::Heading => {
            attr("role", "heading");
            attr("aria-level", &s.level.to_string());
            text = name;
            "div"
        }
        Role::Icon => {
            attr("aria-hidden", "true");
            "span"
        }
        Role::Image => {
            if name.is_empty() && s.accessible_label.is_empty() {
                attr("aria-hidden", "true");
            } else {
                attr("role", "img");
                if s.accessible_label.is_empty() {
                    attr("aria-label", &name);
                }
            }
            "div"
        }
        Role::Button => {
            attr("type", "button");
            if s.disabled {
                attr("disabled", "");
            }
            text = name;
            "button"
        }
        Role::Checkbox | Role::Radio | Role::Switch => {
            attr(
                "role",
                match s.role {
                    Role::Checkbox => "checkbox",
                    Role::Radio => "radio",
                    _ => "switch",
                },
            );
            attr("aria-checked", on(s.checked.unwrap_or(false)));
            disabled(&mut a, s);
            tabindex(&mut a);
            text = name;
            "div"
        }
        Role::Slider | Role::Progress => {
            attr(
                "role",
                if s.role == Role::Slider {
                    "slider"
                } else {
                    "progressbar"
                },
            );
            attr("aria-valuemin", "0");
            attr("aria-valuemax", "1000");
            if let Some(v) = s.value {
                attr("aria-valuenow", &v.to_string());
                attr("aria-valuetext", &format!("{} percent", v / 10));
            }
            if !name.is_empty() && s.accessible_label.is_empty() {
                attr("aria-label", &name);
            }
            disabled(&mut a, s);
            tabindex(&mut a);
            "div"
        }
        Role::ListItem | Role::Tab => {
            let role = match (s.role, parent) {
                (Role::Tab, _) => "tab",
                (_, Role::Menu) => "menuitem",
                _ => "option",
            };
            attr("role", role);
            if let Some(sel) = s.selected {
                attr(
                    if role == "menuitem" {
                        "aria-current"
                    } else {
                        "aria-selected"
                    },
                    on(sel),
                );
            }
            disabled(&mut a, s);
            if s.role == Role::Tab && parent == Role::TabList {
                a.push_str(if s.roving_tabstop {
                    " tabindex=\"0\""
                } else {
                    " tabindex=\"-1\""
                });
            } else {
                tabindex(&mut a);
            }
            text = name;
            "div"
        }
        Role::TextField => {
            attr("type", "text");
            attr("value", &s.name);
            if !s.hint.is_empty() {
                attr("placeholder", &s.hint);
                if s.accessible_label.is_empty() {
                    attr("aria-label", &s.hint);
                }
            }
            if s.disabled {
                attr("disabled", "");
            }
            "input"
        }
        Role::ScrollArea => {
            match inside {
                Role::ListItem => attr("role", "listbox"),
                Role::Tab => attr("role", "tablist"),
                _ => attr("role", "group"),
            }
            "div"
        }
        Role::Dialog => {
            attr("role", "dialog");
            attr("aria-modal", "true");
            if !name.is_empty() && s.accessible_label.is_empty() {
                attr("aria-label", &name);
            }
            "div"
        }
        Role::Menu => {
            attr("role", "menu");
            if !name.is_empty() && s.accessible_label.is_empty() {
                attr("aria-label", &name);
            }
            "div"
        }
        Role::Toast => {
            // The announcement is made by the page's own live region, once; this copy is for reading by.
            attr("role", "status");
            attr("aria-live", "off");
            text = name;
            "div"
        }
    };
    (tag, a, text)
}

fn disabled(a: &mut String, s: &Row) {
    if s.disabled {
        a.push_str(" aria-disabled=\"true\"");
    }
}

#[cfg(test)]
mod tests {
    use fusuma_render::Rect as R;
    use fusuma_ui::{ButtonVariant, CrossAlign, Style, TextRole, Theme, Tree};
    use sumie::Rgba;

    use super::*;

    const THEME: Theme = Theme::DARK;

    fn screen() -> Rgba {
        sumie::new(300, 300).unwrap()
    }

    fn page(t: &Tree<32>) -> Page {
        page_of(|visit| t.semantics().for_each(|s| visit(&s)))
    }

    fn form() -> (Tree<32>, NodeId, NodeId) {
        let mut t = Tree::<32>::new();
        let root = t
            .column(
                None,
                Style::new().gap(4).padding(8).align(CrossAlign::Stretch),
            )
            .unwrap();
        t.label(Some(root), "Settings", TextRole::Title).unwrap();
        let save = t
            .button(Some(root), "Save <now>", ButtonVariant::Primary)
            .unwrap();
        let off = t
            .button(Some(root), "Delete", ButtonVariant::Secondary)
            .unwrap();
        t.checkbox(Some(root), "Notify me", true).unwrap();
        t.slider(Some(root), 300).unwrap();
        t.text_input(Some(root), "A \"quoted\" & name").unwrap();
        t.set_enabled(off, false);
        t.update(&screen(), &THEME, R::new(0, 0, 300, 300));
        (t, save, off)
    }

    #[test]
    fn every_widget_is_an_element_with_its_role_name_state_and_place() {
        let (t, save, _) = form();
        let p = page(&t);
        let h = &p.html;
        assert!(
            h.contains(&format!("<button data-fid=\"{}\"", save.to_raw())),
            "{h}"
        );
        assert!(
            h.contains(">Save &lt;now&gt;</button>"),
            "the name is escaped: {h}"
        );
        assert!(
            h.contains("role=\"checkbox\"") && h.contains("aria-checked=\"true\""),
            "{h}"
        );
        assert!(
            h.contains("role=\"slider\"") && h.contains("aria-valuenow=\"300\""),
            "{h}"
        );
        assert!(h.contains("aria-valuetext=\"30 percent\""), "{h}");
        assert!(
            h.contains("role=\"heading\"")
                && h.contains("aria-level=\"1\"")
                && h.contains(">Settings</div>"),
            "{h}"
        );
        assert!(h.contains("<input data-fid="), "{h}");
        assert!(
            h.contains("value=\"A &quot;quoted&quot; &amp; name\""),
            "{h}"
        );
        assert!(h.contains(" disabled=\"\""), "the disabled button: {h}");
        assert!(
            h.contains("style=\"left:"),
            "each element has its place: {h}"
        );
        // Nothing the page could run: no raw angle bracket from a name.
        assert!(!h.contains("<now>"), "{h}");
    }

    #[test]
    fn the_tree_nests_and_every_tag_is_closed() {
        let (t, ..) = form();
        let h = page(&t).html;
        // The column is the one outer div; everything else is inside it.
        assert!(h.starts_with("<div data-fid="), "{h}");
        assert!(h.ends_with("</div>"), "{h}");
        for tag in ["div", "button", "span"] {
            let open = h.matches(&format!("<{tag} ")).count();
            assert_eq!(open, h.matches(&format!("</{tag}>")).count(), "{tag}: {h}");
        }
    }

    #[test]
    fn the_keyboard_focus_is_the_page_focus() {
        let (mut t, save, _) = form();
        assert_eq!(page(&t).focus, None);
        assert!(t.focus(save));
        assert_eq!(page(&t).focus, Some(save));
        assert_eq!(widget_of_fid(save.to_raw()), save);
    }

    #[test]
    fn list_rows_are_options_in_a_listbox_and_tabs_are_in_a_tablist() {
        let mut t = Tree::<32>::new();
        let root = t.column(None, Style::new()).unwrap();
        let list = t.column(Some(root), Style::new()).unwrap();
        t.list_item(Some(list), "One", true).unwrap();
        t.list_item(Some(list), "Two", false).unwrap();
        let tabs = t.row(Some(root), Style::new()).unwrap();
        t.tab(Some(tabs), None, "A", true).unwrap();
        t.tab(Some(tabs), None, "B", false).unwrap();
        t.update(&screen(), &THEME, R::new(0, 0, 300, 300));
        let h = page_of(|v| t.semantics().for_each(|s| v(&s))).html;
        assert_eq!(h.matches("role=\"listbox\"").count(), 1, "{h}");
        assert_eq!(h.matches("role=\"option\"").count(), 2, "{h}");
        assert_eq!(h.matches("role=\"tablist\"").count(), 1, "{h}");
        assert_eq!(h.matches("role=\"tab\"").count(), 2, "{h}");
        assert!(
            h.contains("aria-selected=\"true\"") && h.contains("aria-selected=\"false\""),
            "{h}"
        );
    }

    #[test]
    fn a_scroll_area_of_rows_is_the_listbox() {
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new()).unwrap();
        let scroll = t.scroll(Some(root), Style::new()).unwrap();
        t.list_item(Some(scroll), "One", false).unwrap();
        t.update(&screen(), &THEME, R::new(0, 0, 300, 300));
        let h = page_of(|v| t.semantics().for_each(|s| v(&s))).html;
        assert!(h.contains("role=\"listbox\""), "{h}");
        assert!(!h.contains("role=\"group\""), "{h}");
    }

    #[test]
    fn an_icon_is_hidden_and_an_icon_only_button_is_named_by_its_icon() {
        let mut t = Tree::<8>::new();
        let root = t.row(None, Style::new()).unwrap();
        t.icon(Some(root), fusuma_icons::Icon::ArrowLeft).unwrap();
        let b = t.button(Some(root), "", ButtonVariant::Secondary).unwrap();
        t.set_icon(b, Some(fusuma_icons::Icon::ArrowLeft));
        t.update(&screen(), &THEME, R::new(0, 0, 300, 100));
        let h = page_of(|v| t.semantics().for_each(|s| v(&s))).html;
        assert!(
            h.contains("<span data-fid") && h.contains("aria-hidden=\"true\""),
            "{h}"
        );
        assert!(h.contains(">arrow left</button>"), "{h}");
    }

    #[test]
    fn escape_keeps_a_name_from_breaking_out_of_an_attribute_or_a_tag() {
        assert_eq!(
            escape("a&b<c>\"d\"'e"),
            "a&amp;b&lt;c&gt;&quot;d&quot;&#39;e"
        );
        assert_eq!(escape("line\nbreak\ttab"), "line break tab");
        assert_eq!(escape("ünï 襖"), "ünï 襖");
    }

    #[test]
    fn an_empty_screen_is_an_empty_page_and_a_toast_is_announced() {
        let p = page_of(|_| {});
        assert_eq!(p, Page::default());
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new()).unwrap();
        t.label(Some(root), "x", TextRole::Body).unwrap();
        t.update(&screen(), &THEME, R::new(0, 0, 100, 100));
        assert_eq!(page_of(|v| t.semantics().for_each(|s| v(&s))).announce, "");
    }

    #[test]
    fn a_spacer_is_left_out_an_empty_box_still_has_a_size_and_a_field_has_no_closing_tag() {
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new()).unwrap();
        t.spacer(Some(root), Style::new()).unwrap();
        let empty = t.column(Some(root), Style::new()).unwrap();
        let field = t.text_input(Some(root), "").unwrap();
        t.set_placeholder(field, "Your name");
        t.update(&screen(), &THEME, R::new(0, 0, 300, 300));
        let h = page_of(|v| t.semantics().for_each(|s| v(&s))).html;
        assert_eq!(
            h.matches("data-fid=").count(),
            3,
            "root, empty box and field, no spacer: {h}"
        );
        assert!(
            h.contains(&format!(
                "<div data-fid=\"{}\" style=\"left:",
                empty.to_raw()
            )),
            "{h}"
        );
        assert!(
            h.contains("placeholder=\"Your name\"") && h.contains("aria-label=\"Your name\""),
            "{h}"
        );
        assert!(!h.contains("</input>"), "{h}");
        assert!(
            !h.contains("width:0px") && !h.contains("height:0px"),
            "never a zero size: {h}"
        );
    }

    #[test]
    fn a_dialog_is_modal_and_menu_rows_are_menu_items() {
        let mut t = Tree::<32>::new();
        let root = t.column(None, Style::new()).unwrap();
        let open = t
            .button(Some(root), "Open", ButtonVariant::Primary)
            .unwrap();
        let menu = t.menu(Some(root), Style::new()).unwrap();
        t.list_item(Some(menu), "Share", false).unwrap();
        let dialog = t.dialog(Some(root), Style::new()).unwrap();
        t.label(Some(dialog), "Sure?", TextRole::Title).unwrap();
        t.update(&screen(), &THEME, R::new(0, 0, 300, 300));
        t.open_menu(menu, open);
        t.update(&screen(), &THEME, R::new(0, 0, 300, 300));
        let h = page_of(|v| t.semantics().for_each(|s| v(&s))).html;
        assert!(
            h.contains("role=\"menu\"") && h.contains("role=\"menuitem\""),
            "{h}"
        );
        assert!(!h.contains("role=\"option\""), "{h}");
        t.close_menu(menu);
        t.open_dialog(dialog);
        t.update(&screen(), &THEME, R::new(0, 0, 300, 300));
        let h = page_of(|v| t.semantics().for_each(|s| v(&s))).html;
        assert!(
            h.contains("role=\"dialog\"") && h.contains("aria-modal=\"true\""),
            "{h}"
        );
    }

    #[test]
    fn heading_levels_follow_how_deep_the_headings_are_and_a_bar_is_named_by_the_label_before_it() {
        let mut t = Tree::<32>::new();
        let root = t.column(None, Style::new()).unwrap();
        t.label(Some(root), "Page", TextRole::Title).unwrap();
        let card = t.column(Some(root), Style::new()).unwrap();
        t.label(Some(card), "Section", TextRole::Title).unwrap();
        t.label(Some(card), "Downloading", TextRole::Body).unwrap();
        t.progress_bar(Some(card), 300).unwrap();
        t.label(Some(root), "Volume", TextRole::Body).unwrap();
        t.progress_bar(Some(root), 500).unwrap();
        t.label(Some(root), "Other", TextRole::Body).unwrap();
        t.spinner(Some(root)).unwrap();
        t.update(&screen(), &THEME, R::new(0, 0, 300, 400));
        let h = page_of(|v| t.semantics().for_each(|s| v(&s))).html;
        let level = |name: &str| {
            let at = h.find(&format!(">{name}<")).unwrap();
            let open = &h[..at];
            open[open.rfind("aria-level=\"").unwrap() + 12..]
                .chars()
                .next()
                .unwrap()
        };
        assert_eq!(level("Page"), '1', "{h}");
        assert_eq!(level("Section"), '2', "{h}");
        assert!(
            h.contains("aria-label=\"Downloading\"") && h.contains("aria-label=\"Volume\""),
            "{h}"
        );
        assert!(
            h.contains("aria-label=\"Loading\"") && !h.contains("aria-label=\"Other\""),
            "its own name wins: {h}"
        );
    }

    #[test]
    fn behind_an_open_dialog_everything_is_inert_but_the_dialog_and_what_holds_it() {
        let mut t = Tree::<32>::new();
        let root = t.column(None, Style::new()).unwrap();
        t.button(Some(root), "Behind", ButtonVariant::Primary)
            .unwrap();
        let dialog = t.dialog(Some(root), Style::new()).unwrap();
        t.button(Some(dialog), "Yes", ButtonVariant::Primary)
            .unwrap();
        t.update(&screen(), &THEME, R::new(0, 0, 300, 300));
        let none = page_of(|v| t.semantics().for_each(|s| v(&s))).html;
        assert!(!none.contains("inert"), "{none}");
        t.open_dialog(dialog);
        t.update(&screen(), &THEME, R::new(0, 0, 300, 300));
        let h = page_of(|v| t.semantics().for_each(|s| v(&s))).html;
        let tag = |name: &str| {
            let at = h.find(&format!(">{name}</")).unwrap();
            let start = h[..at].rfind('<').unwrap();
            h[start..at].to_owned()
        };
        assert!(tag("Behind").contains(" inert"), "{h}");
        assert!(!tag("Yes").contains("inert"), "{h}");
        assert_eq!(
            h.matches(" inert").count(),
            1,
            "the root and the dialog stay reachable: {h}"
        );
    }
}

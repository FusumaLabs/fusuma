//! The semantic tree: a read-only description of every widget that is on the screen, with no pixels in it. A role, a
//! name, a state, a rectangle, and where it sits in the tree. Anything that presents the tree some other way reads it:
//! the text UI draws cells from it, and an accessibility bridge (a screen reader) describes the same widgets from it.

use fusuma_render::Rect;

use crate::focus::Key;
use crate::theme::TextRole;
use crate::tree::{Kind, NodeId, Tree};

/// What a widget is, for someone who cannot see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// A container: a row, a column, or a modal panel's background.
    Group,
    /// A text.
    Label,
    /// A heading.
    Heading,
    /// An icon (its name is its character).
    Icon,
    /// A paragraph of wrapped text.
    Paragraph,
    /// A button.
    Button,
    /// A checkbox.
    Checkbox,
    /// A radio button.
    Radio,
    /// A switch.
    Switch,
    /// A slider.
    Slider,
    /// A picture.
    Image,
    /// A progress bar.
    Progress,
    /// A row of a list.
    ListItem,
    /// A hierarchy container.
    Tree,
    /// A row of a hierarchy.
    TreeItem,
    /// An accessible group of tabs.
    TabList,
    /// A tab.
    Tab,
    /// A text field.
    TextField,
    /// A container that scrolls.
    ScrollArea,
    /// A modal dialog.
    Dialog,
    /// A menu.
    Menu,
    /// A message that shows for a while.
    Toast,
    /// Empty space.
    Spacer,
}

/// One widget, as it is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Semantic<'a> {
    /// The handle of the widget.
    pub id: NodeId,
    /// The name the app gave it, if it did (see [`Tree::set_id`]).
    pub app_id: Option<crate::Id>,
    /// What it is.
    pub role: Role,
    /// Its text: a label's text, a button's name, a text field's content, a toast's message.
    pub name: &'a str,
    /// Explicit accessible label resolved from the named label node, independent of value and placeholder.
    pub accessible_label: &'a str,
    /// The live, visible error label describing this invalid text input, if any.
    pub error_message: Option<NodeId>,
    /// A text field's hint while it is empty (its placeholder); empty otherwise.
    pub hint: &'a str,
    /// An icon in front of the name (a button, list item or tab).
    pub icon: Option<fusuma_icons::Icon>,
    /// On or off, for a checkbox, a radio button, a switch.
    pub checked: Option<bool>,
    /// Chosen, for a list item or a tab.
    pub selected: Option<bool>,
    /// One-based hierarchy level, for a tree row.
    pub level: Option<u32>,
    /// Whether a hierarchy branch is expanded; leaves have no value.
    pub expanded: Option<bool>,
    /// A slider's or a progress bar's value in thousandths; how far a scroll area is scrolled in pixels.
    pub value: Option<i32>,
    /// Where it is on the screen.
    pub rect: Rect,
    /// How many containers it is inside.
    pub depth: usize,
    /// Whether it cannot be used (itself or through an ancestor).
    pub disabled: bool,
    /// Whether the keyboard acts on it.
    pub focused: bool,
    /// Whether the pointer is over it.
    pub hovered: bool,
    /// Whether it is being pressed.
    pub pressed: bool,
    /// Whether it listens for a long press or a swipe (see [`Tree::set_long_press`]).
    pub gestures: bool,
}

/// What an assistive technology asks of a widget. It is the same thing a person does with a finger or a key, in words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Assist<'a> {
    /// A tap or Enter: press a button, tick a box, choose a row or a tab.
    Click(NodeId),
    /// Move the keyboard focus to it.
    Focus(NodeId),
    /// Request a hierarchy branch to expand or collapse.
    Expand(NodeId, bool),
    /// Deliver a navigation key to a named hierarchy row, bypassing global shortcuts.
    TreeKey(NodeId, Key),
    /// Deliver an unmodified navigation key to an existing tab, bypassing global shortcuts.
    TabKey(NodeId, Key),
    /// Move a slider or splitter one step up (`1`) or down (`-1`), like an arrow key.
    Step(NodeId, i32),
    /// Type this into a text field (it takes the focus first).
    Type(NodeId, &'a str),
    /// Scroll so that it is in view.
    Reveal(NodeId),
}

/// What [`Tree::assist`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Assisted {
    /// It did what was asked.
    Done,
    /// The widget cannot do that (a label cannot be pressed, a disabled button cannot be, one behind a modal cannot).
    Ignored,
    /// The widget is no longer there (the screen changed after it was asked about): refused, never redirected to another.
    Gone,
}

impl<const N: usize> Tree<N> {
    // The relationship belongs to the live parent, not the editor. Both exact handles must
    // still name its direct children; slot reuse, reparenting and removal cannot redirect it.
    fn accessible_label(&self, editor: NodeId) -> &str {
        let Some(i) = self.slot(editor) else {
            return "";
        };
        let Some(p) = self.nodes[i].parent.map(usize::from) else {
            return "";
        };
        let Kind::LabelledStack {
            label: Some(label),
            target: Some(target),
            ..
        } = self.nodes[p].kind
        else {
            return "";
        };
        if target != editor {
            return "";
        }
        let Some(at) = self.slot(label) else {
            return "";
        };
        if self.nodes[at].parent != Some(p as u16) || self.is_absent(at) {
            return "";
        }
        match &self.nodes[at].kind {
            Kind::Label { text, .. } => text.as_str(),
            _ => "",
        }
    }

    // Resolve the exact, live sibling again on every visit; moved, hidden and reused
    // slots cannot make a different message describe the editor.
    fn error_message(&self, editor: NodeId) -> Option<NodeId> {
        let i = self.slot(editor)?;
        if !matches!(self.nodes[i].kind, Kind::TextInput { .. }) {
            return None;
        }
        let p = self.nodes[i].parent.map(usize::from)?;
        let Kind::LabelledStack {
            target: Some(target),
            error: Some(error),
            ..
        } = self.nodes[p].kind
        else {
            return None;
        };
        if target != editor {
            return None;
        }
        let e = self.slot(error)?;
        if self.nodes[p].parent.is_none()
            || self.nodes[e].parent != self.nodes[p].parent
            || self.is_absent(e)
            || !matches!(self.nodes[e].kind, Kind::Label { .. })
        {
            return None;
        }
        Some(error)
    }

    /// Does what an assistive technology asks (see [`Assist`]).
    pub fn assist(&mut self, request: Assist<'_>) -> Assisted {
        let (Assist::Click(id)
        | Assist::Focus(id)
        | Assist::Expand(id, _)
        | Assist::TreeKey(id, _)
        | Assist::TabKey(id, _)
        | Assist::Step(id, _)
        | Assist::Type(id, _)
        | Assist::Reveal(id)) = request;
        if self.semantic(id).is_none() {
            return Assisted::Gone;
        }
        let done = |ok: bool| {
            if ok {
                Assisted::Done
            } else {
                Assisted::Ignored
            }
        };
        match request {
            Assist::Click(id) => done(self.activate_node(id)),
            Assist::Focus(id) => done(self.focus(id)),
            Assist::Expand(id, expanded) => done(self.hierarchy_request_expand(id, expanded)),
            Assist::TreeKey(id, key) => {
                let Some(i) = self.slot(id) else {
                    return Assisted::Gone;
                };
                if !matches!(
                    key,
                    Key::Up
                        | Key::Down
                        | Key::Left
                        | Key::Right
                        | Key::Home
                        | Key::End
                        | Key::Activate
                ) || !self.hierarchy_member(i)
                    || !self.focus(id)
                {
                    return Assisted::Ignored;
                }
                done(self.hierarchy_key(i, key))
            }
            Assist::TabKey(id, key) => {
                let Some(i) = self.slot(id) else {
                    return Assisted::Gone;
                };
                if !matches!(key, Key::Left | Key::Right | Key::Home | Key::End)
                    || self.tab_group_parent(i).is_none()
                    || !self.tab_group_usable(i)
                    || !self.focus(id)
                {
                    return Assisted::Ignored;
                }
                done(self.tab_group_key(i, key))
            }
            Assist::Step(id, by) => {
                let Some(v) = self.slider_value(id) else {
                    // A custom widget is stepped with the arrow keys.
                    let key = if by < 0 { Key::Left } else { Key::Right };
                    let used = self
                        .slot(id)
                        .filter(|&i| self.focusable(i))
                        .is_some_and(|i| self.custom_key(i, key));
                    return done(used);
                };
                let Some(i) = self.slot(id) else {
                    return Assisted::Gone;
                };
                if !self.focusable(i) {
                    return Assisted::Ignored;
                }
                if by != 0 {
                    let step = crate::focus::SLIDER_STEP;
                    let to = if by > 0 {
                        v.saturating_add(step).min(1000)
                    } else {
                        v.saturating_sub(step)
                    };
                    self.move_slider(i, to);
                    // Like an arrow key, a splitter ends the adjustment even at a bound.
                    if matches!(self.nodes[i].kind, Kind::Splitter { .. }) {
                        self.push_action(crate::Action {
                            source: id,
                            kind: crate::ActionKind::Released,
                        });
                    }
                }
                Assisted::Done
            }
            Assist::Type(id, text) => {
                if !self.focus(id) {
                    return Assisted::Ignored;
                }
                self.type_text(text);
                Assisted::Done
            }
            Assist::Reveal(id) => {
                if self.hierarchy_depth(id).is_some() {
                    if let Some(i) = self.slot(id) {
                        self.pending_reveal = Some(id);
                        self.request(i, crate::tree::Flags::LAYOUT);
                    }
                } else {
                    self.scroll_to(id, 0);
                }
                Assisted::Done
            }
        }
    }

    /// Every widget on the screen, in tree order (a parent before its children, which is also reading order), with its
    /// depth. A dialog or menu that is closed is not there, nor is what is inside it, nor a toast that is not
    /// showing.
    pub fn semantics(&self) -> impl Iterator<Item = Semantic<'_>> + '_ {
        let root = self.root.map(usize::from);
        let mut cur = root;
        core::iter::from_fn(move || {
            loop {
                let i = cur?;
                let top = root?;
                if self.is_absent(i) {
                    // Not there: nothing under it either.
                    cur = self.after_subtree(i, top);
                    continue;
                }
                cur = self.preorder_next(i, top);
                return Some(self.semantic_of(i));
            }
        })
    }

    /// The description of widget `id`, if it is on the screen.
    #[must_use]
    pub fn semantic(&self, id: NodeId) -> Option<Semantic<'_>> {
        let i = self.slot(id)?;
        // Not there if it, or what it is inside, is closed.
        let mut cur = Some(i);
        while let Some(c) = cur {
            if self.is_absent(c) {
                return None;
            }
            cur = self.nodes[c].parent.map(usize::from);
        }
        Some(self.semantic_of(i))
    }

    /// Whether node `i` is not on the screen by itself: a closed dialog, a toast that is not showing.
    pub(crate) fn is_absent(&self, i: usize) -> bool {
        if self.nodes[i].hidden() {
            return true;
        }
        match self.nodes[i].kind {
            Kind::Dialog { open, .. } => !open && !self.dialog_visible(i),
            Kind::Toast { phase, .. } => phase == crate::toast::Phase::Hidden,
            _ => false,
        }
    }

    fn semantic_of(&self, i: usize) -> Semantic<'_> {
        let n = &self.nodes[i];
        let id = self.id_of(i);
        let mut depth = 0;
        let mut up = n.parent.map(usize::from);
        while let Some(p) = up {
            depth += 1;
            up = self.nodes[p].parent.map(usize::from);
        }
        let (role, name, hint, icon, checked, selected, value) = match &n.kind {
            Kind::Stack(_, crate::tree::StackRole::Hierarchy(name)) => {
                (Role::Tree, name.as_str(), "", None, None, None, None)
            }
            Kind::Stack(_, crate::tree::StackRole::TabList(name)) => {
                (Role::TabList, name.as_str(), "", None, None, None, None)
            }
            Kind::Stack(_, crate::tree::StackRole::Ordinary)
            | Kind::LabelledStack { .. }
            | Kind::Flow { .. } => (Role::Group, "", "", None, None, None, None),
            Kind::Spacer | Kind::Surface { .. } => (Role::Spacer, "", "", None, None, None, None),
            Kind::Label { text, role } => {
                let r = match role {
                    TextRole::Title => Role::Heading,
                    TextRole::Icon => Role::Icon,
                    _ => Role::Label,
                };
                (r, text.as_str(), "", None, None, None, None)
            }
            Kind::Paragraph { text, .. } => {
                (Role::Paragraph, text.as_str(), "", None, None, None, None)
            }
            Kind::Button { text, icon, .. } => {
                (Role::Button, text.as_str(), "", *icon, None, None, None)
            }
            Kind::Checkbox { text, checked } => (
                Role::Checkbox,
                text.as_str(),
                "",
                None,
                Some(*checked),
                None,
                None,
            ),
            Kind::Radio { text, checked } => (
                Role::Radio,
                text.as_str(),
                "",
                None,
                Some(*checked),
                None,
                None,
            ),
            Kind::Switch { text, on } => {
                (Role::Switch, text.as_str(), "", None, Some(*on), None, None)
            }
            Kind::ListItem {
                text,
                selected,
                icon,
                hierarchy,
                action,
            } => (
                if hierarchy.is_some() {
                    Role::TreeItem
                } else if *action {
                    Role::Button
                } else {
                    Role::ListItem
                },
                text.as_str(),
                "",
                *icon,
                None,
                if *action { None } else { Some(*selected) },
                None,
            ),
            Kind::Tab {
                text,
                selected,
                icon,
            } => (
                Role::Tab,
                text.as_str(),
                "",
                *icon,
                None,
                Some(*selected),
                None,
            ),
            Kind::Progress { permille } => (
                Role::Progress,
                "",
                "",
                None,
                None,
                None,
                Some(i32::from(*permille)),
            ),
            Kind::Segments { permille, .. } => (
                Role::Progress,
                "",
                "",
                None,
                None,
                None,
                Some(i32::from(*permille)),
            ),
            Kind::Sprite { .. } => (Role::Image, "", "", None, None, None, None),
            Kind::Gauge { permille, text } => (
                Role::Progress,
                text.as_str(),
                "",
                None,
                None,
                None,
                Some(i32::from(*permille)),
            ),
            Kind::Chart { .. } => (Role::Image, "Chart", "", None, None, None, None),
            Kind::Custom { .. } => {
                let d = self
                    .describe_custom(i)
                    .unwrap_or(crate::custom::Description::new(Role::Group));
                (d.role, d.label, "", None, d.checked, None, d.value)
            }
            Kind::Image { .. } => (Role::Image, "", "", None, None, None, None),
            Kind::Spinner { .. } => (Role::Progress, "Loading", "", None, None, None, None),
            Kind::Slider { permille } | Kind::Splitter { permille } => (
                Role::Slider,
                "",
                "",
                None,
                None,
                None,
                Some(i32::from(*permille)),
            ),
            Kind::TextInput {
                text, placeholder, ..
            } => (
                Role::TextField,
                text.as_str(),
                *placeholder,
                None,
                None,
                None,
                None,
            ),
            Kind::Dialog { popover, .. } => (
                if popover.is_some() {
                    Role::Menu
                } else {
                    Role::Dialog
                },
                "",
                "",
                None,
                None,
                None,
                None,
            ),
            Kind::Toast { text, .. } => (Role::Toast, text.as_str(), "", None, None, None, None),
            Kind::Scroll { offset, .. } => {
                (Role::ScrollArea, "", "", None, None, None, Some(*offset))
            }
        };
        let hierarchy = match n.kind {
            Kind::ListItem { hierarchy, .. } => hierarchy,
            _ => None,
        };
        Semantic {
            id,
            app_id: self.id_of_node(id),
            role,
            name,
            accessible_label: self.accessible_label(id),
            error_message: self.error_message(id),
            hint,
            icon,
            checked,
            selected,
            level: hierarchy.map(|h| h.depth.saturating_add(1)),
            expanded: hierarchy.and_then(|h| h.expanded),
            value,
            rect: n.rect,
            depth,
            disabled: n.disabled_eff,
            focused: self.focus == Some(id),
            hovered: n.hovered(),
            pressed: n.active,
            gestures: n.gestures != 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use fusuma_render::Rect;
    use sumie::Rgba;

    use super::*;
    use crate::theme::{ButtonVariant, Theme};
    use crate::tree::{CrossAlign, Length, Style};

    const THEME: Theme = crate::theme::BITMAP_TEST;

    fn screen() -> Rgba {
        sumie::new(8, 8).unwrap()
    }

    struct Ui {
        t: Tree<32>,
        check: NodeId,
        field: NodeId,
        dialog: NodeId,
        toast: NodeId,
    }

    fn ui() -> Ui {
        let mut t = Tree::<32>::new();
        let root = t
            .column(
                None,
                Style::new().gap(4).padding(4).align(CrossAlign::Stretch),
            )
            .unwrap();
        t.label(Some(root), "Settings", TextRole::Title).unwrap();
        let row = t.row(Some(root), Style::new().gap(4)).unwrap();
        t.icon(Some(row), fusuma_icons::Icon::Info).unwrap();
        t.button_with_icon(
            Some(row),
            fusuma_icons::Icon::Bold,
            "Save",
            ButtonVariant::Primary,
        )
        .unwrap();
        let check = t.checkbox(Some(root), "Notify", true).unwrap();
        t.radio(Some(root), "Small", false).unwrap();
        t.switch(Some(root), "Wi-Fi", false).unwrap();
        t.slider(Some(root), 250).unwrap();
        t.progress_bar(Some(root), 600).unwrap();
        let field = t.text_input(Some(root), "").unwrap();
        t.set_placeholder(field, "Name");
        let bar = t.tab_bar(Some(root), Style::new()).unwrap();
        t.tab(Some(bar), None, "One", true).unwrap();
        t.tab(Some(bar), Some(fusuma_icons::Icon::Type), "Two", false)
            .unwrap();
        let list = t
            .scroll(
                Some(root),
                Style::new()
                    .height(Length::Fixed(60))
                    .align(CrossAlign::Stretch),
            )
            .unwrap();
        t.list_item(Some(list), "Row", true).unwrap();
        t.paragraph(Some(root), "A paragraph", TextRole::Body)
            .unwrap();
        let dialog = t.dialog(Some(root), Style::new().padding(8)).unwrap();
        t.label(Some(dialog), "Sure?", TextRole::Body).unwrap();
        let toast = t.toast(Some(root)).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 300, 400));
        Ui {
            t,
            check,
            field,
            dialog,
            toast,
        }
    }

    fn roles(t: &Tree<32>) -> Vec<(usize, Role)> {
        t.semantics().map(|s| (s.depth, s.role)).collect()
    }

    #[test]
    fn every_widget_is_described_in_reading_order_with_its_depth() {
        let u = ui();
        use Role::*;
        assert_eq!(
            roles(&u.t),
            [
                (0, Group),
                (1, Heading),
                (1, Group),
                (2, Icon),
                (2, Button),
                (1, Checkbox),
                (1, Radio),
                (1, Switch),
                (1, Slider),
                (1, Progress),
                (1, TextField),
                (1, TabList),
                (2, Tab),
                (2, Tab),
                (1, ScrollArea),
                (2, ListItem),
                (1, Paragraph),
            ],
            "the closed dialog and the hidden toast are not there"
        );
        // 17 shown of 17 + the dialog (and its label) + the toast.
        assert_eq!(u.t.semantics().count(), u.t.len() - 3);
    }

    #[test]
    fn names_states_and_values_are_what_the_widgets_hold() {
        let u = ui();
        let by = |role: Role| {
            u.t.semantics()
                .filter(move |s| s.role == role)
                .collect::<Vec<_>>()
        };
        assert_eq!(by(Role::Heading)[0].name, "Settings");
        let b = by(Role::Button)[0];
        assert_eq!((b.name, b.icon), ("Save", Some(fusuma_icons::Icon::Bold)));
        let info = fusuma_icons::Icon::Info.glyph();
        assert_eq!(by(Role::Icon)[0].name, info.encode_utf8(&mut [0; 4]));
        assert_eq!(by(Role::Checkbox)[0].checked, Some(true));
        assert_eq!(by(Role::Radio)[0].checked, Some(false));
        assert_eq!(by(Role::Switch)[0].checked, Some(false));
        assert_eq!(by(Role::Slider)[0].value, Some(250));
        assert_eq!(by(Role::Progress)[0].value, Some(600));
        let f = by(Role::TextField)[0];
        assert_eq!((f.name, f.hint), ("", "Name"));
        let tabs = by(Role::Tab);
        assert_eq!(
            (tabs[0].selected, tabs[1].selected, tabs[1].icon),
            (Some(true), Some(false), Some(fusuma_icons::Icon::Type))
        );
        assert_eq!(by(Role::ListItem)[0].selected, Some(true));
        assert_eq!(by(Role::ScrollArea)[0].value, Some(0));
        assert_eq!(by(Role::Paragraph)[0].name, "A paragraph");
        let r = by(Role::Checkbox)[0].rect;
        assert!(r.w > 0 && r.h > 0, "a rectangle on the screen: {r:?}");
    }

    #[test]
    fn it_follows_the_state_focus_disabled_and_what_is_open() {
        let mut u = ui();
        u.t.set_checked(u.check, false);
        u.t.focus(u.field);
        u.t.set_enabled(u.check, false);
        u.t.update(&screen(), &THEME, Rect::new(0, 0, 300, 400));
        let s = u.t.semantic(u.check).unwrap();
        assert_eq!(
            (s.checked, s.disabled, s.focused),
            (Some(false), true, false)
        );
        let f = u.t.semantic(u.field).unwrap();
        assert!(f.focused && !f.disabled);
        u.t.type_text("Ana");
        assert_eq!(u.t.semantic(u.field).unwrap().name, "Ana");
        // A dialog appears with its content; a toast with its message.
        assert!(u.t.semantic(u.dialog).is_none());
        u.t.open_dialog(u.dialog);
        u.t.show_toast(u.toast, "Saved", 1000);
        u.t.update(&screen(), &THEME, Rect::new(0, 0, 300, 400));
        let all: Vec<_> = u.t.semantics().collect();
        let d = all.iter().find(|s| s.role == Role::Dialog).unwrap();
        assert_eq!(d.id, u.dialog);
        assert!(
            all.iter()
                .any(|s| s.role == Role::Label && s.name == "Sure?" && s.depth == 2)
        );
        assert_eq!(
            all.iter().find(|s| s.role == Role::Toast).unwrap().name,
            "Saved"
        );
        // Closed again (and its animation done): gone.
        u.t.close_dialog(u.dialog);
        u.t.advance(&THEME, 5000);
        u.t.update(&screen(), &THEME, Rect::new(0, 0, 300, 400));
        assert!(u.t.semantic(u.dialog).is_none());
        assert!(u.t.semantics().all(|s| s.name != "Sure?"));
    }

    #[test]
    fn a_menu_is_a_menu_pressed_and_gesture_flags_show_and_odd_handles_give_nothing() {
        let mut u = ui();
        let root = u.t.root().unwrap();
        let menu = u.t.menu(Some(root), Style::new()).unwrap();
        u.t.list_item(Some(menu), "Copy", false).unwrap();
        u.t.update(&screen(), &THEME, Rect::new(0, 0, 300, 400));
        assert!(u.t.semantic(menu).is_none());
        u.t.open_menu(menu, u.check);
        u.t.update(&screen(), &THEME, Rect::new(0, 0, 300, 400));
        assert_eq!(u.t.semantic(menu).unwrap().role, Role::Menu);
        u.t.set_swipe(u.check, crate::Swipe::Horizontal);
        assert!(u.t.semantic(u.check).unwrap().gestures);
        let gone = u.check;
        u.t.remove(gone);
        assert!(u.t.semantic(gone).is_none());
        assert_eq!(Tree::<4>::new().semantics().count(), 0);
    }

    #[test]
    fn the_name_the_app_gave_a_widget_is_in_its_description() {
        let mut u = ui();
        assert!(u.t.set_id(u.field, crate::Id::new(42)));
        let f = u.t.semantic(u.field).unwrap();
        assert_eq!(f.app_id, Some(crate::Id::new(42)));
        assert_eq!(u.t.semantic(u.check).unwrap().app_id, None);
        let named: Vec<_> = u.t.semantics().filter_map(|s| s.app_id).collect();
        assert_eq!(named, [crate::Id::new(42)]);
    }
}

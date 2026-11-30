//! A [`Ui`] read from text: the shape of a screen and its first values in a TOML file, the messages from the app.
//!
//! ```toml
//! kind = "column"
//! gap = 8
//! children = [
//!   { kind = "title", text = "Settings" },
//!   { kind = "switch", label = "Dark charts", id = 1, checked = true },
//!   { kind = "slider", id = 2, value = 400 },
//!   { kind = "button", label = "Save", id = 9, primary = true },
//! ]
//! ```
//!
//! A file cannot hold a function, so what a widget sends is made by the app: [`Events`] has one function per kind of widget,
//! each given the node's `id` from the file. Nothing in the file runs; a wrong file is an error that says what and where.

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt;

use serde::Deserialize;

use super::Ui;

/// How deep a screen may nest: a hostile file cannot take the stack.
const MAX_DEPTH: usize = 24;

/// How many nodes a screen may have, for the same reason.
const MAX_NODES: usize = 4096;

/// What a screen from a file sends: one function per kind of widget, given the node's `id`.
#[derive(Clone, Copy, Debug)]
pub struct Events<M> {
    /// A button was pressed.
    pub press: fn(u16) -> M,
    /// A checkbox or switch was toggled.
    pub toggle: fn(u16, bool) -> M,
    /// A slider moved (thousandths).
    pub change: fn(u16, u16) -> M,
    /// A text field's text changed.
    pub input: fn(u16, &str) -> M,
}

/// Why a screen could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiError(String);

impl fmt::Display for UiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl core::error::Error for UiError {}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum Doc {
    Text {
        text: String,
    },
    Title {
        text: String,
    },
    Caption {
        text: String,
    },
    Button {
        label: String,
        #[serde(default)]
        id: u16,
        #[serde(default)]
        primary: bool,
    },
    Checkbox {
        label: String,
        #[serde(default)]
        id: u16,
        #[serde(default)]
        checked: bool,
    },
    Switch {
        label: String,
        #[serde(default)]
        id: u16,
        #[serde(default)]
        checked: bool,
    },
    Slider {
        #[serde(default)]
        id: u16,
        #[serde(default)]
        value: u16,
    },
    Field {
        #[serde(default)]
        id: u16,
        #[serde(default)]
        value: String,
    },
    Progress {
        #[serde(default)]
        value: u16,
    },
    Divider,
    Spacer,
    Column {
        #[serde(default)]
        gap: u32,
        #[serde(default)]
        children: Vec<Doc>,
    },
    Row {
        #[serde(default)]
        gap: u32,
        #[serde(default)]
        children: Vec<Doc>,
    },
    Card {
        #[serde(default)]
        gap: u32,
        #[serde(default)]
        children: Vec<Doc>,
    },
}

impl<M: Clone> Ui<M> {
    /// A screen read from TOML text, its widgets sending what `events` makes.
    ///
    /// # Errors
    /// [`UiError`] when the text is not TOML, a node has an unknown `kind` or field, a value is out of range (a slider past 1000),
    /// or the screen nests deeper than 24 or has more than 4096 nodes.
    pub fn from_toml(text: &str, events: Events<M>) -> Result<Self, UiError> {
        let doc: Doc = toml::from_str(text).map_err(|e| UiError(e.to_string()))?;
        let mut count = 0;
        convert(doc, &events, 0, &mut count)
    }
}

fn convert<M: Clone>(
    doc: Doc,
    ev: &Events<M>,
    depth: usize,
    count: &mut usize,
) -> Result<Ui<M>, UiError> {
    *count += 1;
    if depth > MAX_DEPTH {
        return Err(UiError(alloc::format!(
            "the screen nests deeper than {MAX_DEPTH}"
        )));
    }
    if *count > MAX_NODES {
        return Err(UiError(alloc::format!(
            "the screen has more than {MAX_NODES} nodes"
        )));
    }
    let permille = |v: u16, what: &str| {
        if v > 1000 {
            Err(UiError(alloc::format!(
                "a {what} of {v} is past 1000 (thousandths)"
            )))
        } else {
            Ok(v)
        }
    };
    let mut kids = |children: Vec<Doc>| -> Result<Vec<Ui<M>>, UiError> {
        children
            .into_iter()
            .map(|c| convert(c, ev, depth + 1, count))
            .collect()
    };
    Ok(match doc {
        Doc::Text { text } => Ui::Text(text),
        Doc::Title { text } => Ui::Title(text),
        Doc::Caption { text } => Ui::Caption(text),
        Doc::Button { label, id, primary } => Ui::Button {
            label,
            primary,
            on_press: Some((ev.press)(id)),
        },
        Doc::Checkbox { label, id, checked } => Ui::checkbox(label, checked, id, ev.toggle),
        Doc::Switch { label, id, checked } => Ui::switch(label, checked, id, ev.toggle),
        Doc::Slider { id, value } => Ui::slider(permille(value, "slider")?, id, ev.change),
        Doc::Field { id, value } => Ui::text_field(value, id, ev.input),
        Doc::Progress { value } => Ui::Progress(permille(value, "progress")?),
        Doc::Divider => Ui::Divider,
        Doc::Spacer => Ui::Spacer,
        Doc::Column { gap, children } => Ui::Column {
            gap,
            children: kids(children)?,
        },
        Doc::Row { gap, children } => Ui::Row {
            gap,
            children: kids(children)?,
        },
        Doc::Card { gap, children } => Ui::Card {
            gap,
            children: kids(children)?,
        },
    })
}

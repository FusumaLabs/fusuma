//! Allocation-free keyboard decisions for a caller-owned visible tree.
//!
//! This is the navigation model, not a tree widget: callers build the visible preorder from their
//! own data and render it using their existing row views. Selection and expansion remain controlled.

/// One row in visible preorder. Children are present only when their parent is expanded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    /// Number of ancestors. Roots have depth zero.
    pub depth: u32,
    /// `None` for a leaf; `Some` is the current expanded state of a branch.
    pub expanded: Option<bool>,
    /// Whether this row can be selected or toggled. Disabled branches may have enabled children.
    pub enabled: bool,
}

impl Row {
    /// A visible leaf.
    #[must_use]
    pub const fn leaf(depth: u32, enabled: bool) -> Self {
        Self {
            depth,
            expanded: None,
            enabled,
        }
    }

    /// A visible branch.
    #[must_use]
    pub const fn branch(depth: u32, expanded: bool, enabled: bool) -> Self {
        Self {
            depth,
            expanded: Some(expanded),
            enabled,
        }
    }
}

/// Navigation commands for a caller-owned visible preorder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Previous enabled visible row.
    Up,
    /// Next enabled visible row.
    Down,
    /// First enabled visible row.
    Home,
    /// Last enabled visible row.
    End,
    /// Collapse the selected branch, or select its nearest enabled visible ancestor.
    Left,
    /// Expand the selected branch, or select its first enabled visible descendant.
    Right,
    /// Toggle a selected branch; a leaf has no activation decision here.
    Activate,
}

/// An index into the same row slice, for the caller to translate to its own stable ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Select an enabled row.
    Select(usize),
    /// Expand an enabled, collapsed branch.
    Expand(usize),
    /// Collapse an enabled, expanded branch.
    Collapse(usize),
}

/// Decide a key without allocating or mutating the caller's selection or expansion state.
///
/// `rows` must contain the currently visible rows in preorder, with their actual depths. An invalid
/// selection index is treated as no selection. Up, Down, Home and End may leave a disabled row;
/// Left, Right and Activate do not toggle or enter one. Arrows do not wrap. If there is no
/// selection, Down/Home select the first enabled row and Up/End select the last.
#[must_use]
pub fn navigate(rows: &[Row], selected: Option<usize>, key: Key) -> Option<Outcome> {
    let selected = selected.filter(|&i| i < rows.len());
    // A key that leaves the selection where it already was is not an event.
    let choose = |i| (Some(i) != selected).then_some(Outcome::Select(i));
    match key {
        Key::Home => rows.iter().position(|row| row.enabled).and_then(choose),
        Key::End => rows.iter().rposition(|row| row.enabled).and_then(choose),
        Key::Down => {
            let start = selected.map_or(0, |i| i + 1);
            rows.iter()
                .enumerate()
                .skip(start)
                .find(|(_, r)| r.enabled)
                .and_then(|(i, _)| choose(i))
        }
        Key::Up => {
            let end = selected.unwrap_or(rows.len());
            rows[..end]
                .iter()
                .rposition(|row| row.enabled)
                .and_then(choose)
        }
        Key::Left => {
            let i = selected?;
            let row = rows[i];
            if !row.enabled {
                return None;
            }
            if row.expanded == Some(true) {
                return Some(Outcome::Collapse(i));
            }
            let mut depth = row.depth;
            for (j, ancestor) in rows[..i].iter().enumerate().rev() {
                if ancestor.depth < depth {
                    depth = ancestor.depth;
                    if ancestor.enabled {
                        return choose(j);
                    }
                }
            }
            None
        }
        Key::Right => {
            let i = selected?;
            let row = rows[i];
            if !row.enabled {
                return None;
            }
            match row.expanded {
                Some(false) => Some(Outcome::Expand(i)),
                Some(true) => rows
                    .iter()
                    .enumerate()
                    .skip(i + 1)
                    .take_while(|(_, descendant)| descendant.depth > row.depth)
                    .find(|(_, descendant)| descendant.enabled)
                    .and_then(|(j, _)| choose(j)),
                None => None,
            }
        }
        Key::Activate => {
            let i = selected?;
            if !rows[i].enabled {
                return None;
            }
            rows[i].expanded.map(|expanded| {
                if expanded {
                    Outcome::Collapse(i)
                } else {
                    Outcome::Expand(i)
                }
            })
        }
    }
}

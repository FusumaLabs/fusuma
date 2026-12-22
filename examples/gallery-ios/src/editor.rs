//! UTF-16 document snapshots and guarded edits for the UIKit `UITextInput` host.
//!
//! Geometry is queried separately through the host's current renderer. A snapshot
//! is point-in-time, does not hold focus open, and edits can be refused by the app.
use std::ops::Range;

use fusuma::{App, EditorGuard, EditorState, NodeId};

/// Convert a UTF-16 offset to a UTF-8 byte boundary. A split surrogate or an
/// offset past the end is rejected rather than rounded.
#[must_use]
pub fn utf16_to_byte(text: &str, offset: usize) -> Option<usize> {
    let mut units = 0usize;
    for (byte, ch) in text.char_indices() {
        if units == offset {
            return Some(byte);
        }
        units = units.checked_add(ch.len_utf16())?;
        if units > offset {
            return None;
        }
    }
    (units == offset).then_some(text.len())
}

/// Convert a UTF-8 byte boundary to a UTF-16 offset without rounding.
#[must_use]
pub fn byte_to_utf16(text: &str, offset: usize) -> Option<usize> {
    Some(text.get(..offset)?.encode_utf16().count())
}

/// Owned snapshot of the focused editor and its single-line virtual document.
/// If marked text exists, it replaces the committed selection in `document`.
/// Its generation prevents same-value ABA edits within one tree lifetime.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    owner: NodeId,
    epoch: u64,
    generation: u64,
    committed: String,
    cursor: usize,
    anchor: usize,
    marked: String,
    marked_selection: (usize, usize),
    document: String,
    marked_bytes: Option<Range<usize>>,
}

impl Snapshot {
    /// Capture the current focus. Returns `None` for absent or invalid state.
    #[must_use]
    pub fn capture(app: &impl App) -> Option<Self> {
        Self::from_state(app.editor_state()?)
    }

    fn from_state(state: EditorState<'_>) -> Option<Self> {
        let lo = state.cursor.min(state.anchor);
        let hi = state.cursor.max(state.anchor);
        state.text.get(..lo)?;
        state.text.get(hi..)?;
        state.preedit.get(..state.preedit_selection.0)?;
        state.preedit.get(..state.preedit_selection.1)?;
        let (document, marked_bytes) = if state.preedit.is_empty() {
            (state.text.to_owned(), None)
        } else {
            let mut value = String::new();
            value.push_str(&state.text[..lo]);
            value.push_str(state.preedit);
            let end = value.len();
            value.push_str(&state.text[hi..]);
            (value, Some(lo..end))
        };
        Some(Self {
            owner: state.owner,
            epoch: state.epoch,
            generation: state.generation,
            committed: state.text.to_owned(),
            cursor: state.cursor,
            anchor: state.anchor,
            marked: state.preedit.to_owned(),
            marked_selection: state.preedit_selection,
            document,
            marked_bytes,
        })
    }

    pub(crate) fn guard(&self) -> EditorGuard<'_> {
        EditorGuard {
            owner: self.owner,
            epoch: self.epoch,
            generation: self.generation,
            text: &self.committed,
            selection: (self.cursor, self.anchor),
            preedit: &self.marked,
            preedit_selection: self.marked_selection,
        }
    }

    /// Virtual document text. Offsets used by platform APIs count UTF-16 units.
    #[must_use]
    pub fn document(&self) -> &str {
        &self.document
    }

    /// Active and fixed selection ends in UTF-16 units, preserving direction.
    #[must_use]
    pub fn selection(&self) -> Option<(usize, usize)> {
        let (active, fixed) = if let Some(marked) = &self.marked_bytes {
            (
                marked.start.checked_add(self.marked_selection.0)?,
                marked.start.checked_add(self.marked_selection.1)?,
            )
        } else {
            (self.cursor, self.anchor)
        };
        Some((
            byte_to_utf16(&self.document, active)?,
            byte_to_utf16(&self.document, fixed)?,
        ))
    }

    /// Marked range in UTF-16 units, if a composition is active.
    #[must_use]
    pub fn marked_range(&self) -> Option<Range<usize>> {
        let r = self.marked_bytes.as_ref()?;
        Some(byte_to_utf16(&self.document, r.start)?..byte_to_utf16(&self.document, r.end)?)
    }

    /// Select UTF-16 offsets. During composition, only offsets inside the marked
    /// range are supported. The app validates grapheme boundaries and the guard.
    pub fn select(&self, app: &mut impl App, active: usize, fixed: usize) -> bool {
        let Some(active) = utf16_to_byte(&self.document, active) else {
            return false;
        };
        let Some(fixed) = utf16_to_byte(&self.document, fixed) else {
            return false;
        };
        if let Some(marked) = &self.marked_bytes {
            if !(marked.start..=marked.end).contains(&active)
                || !(marked.start..=marked.end).contains(&fixed)
            {
                return false;
            }
            app.editor_preedit(
                self.guard(),
                &self.marked,
                (active - marked.start, fixed - marked.start),
            )
        } else {
            app.editor_select(self.guard(), (active, fixed))
        }
    }

    /// Replace a UTF-16 range. During composition only the entire marked range
    /// can be committed; cross-boundary and partial marked replacements refuse.
    pub fn replace(&self, app: &mut impl App, range: Range<usize>, text: &str) -> bool {
        if range.start > range.end {
            return false;
        }
        let Some(start) = utf16_to_byte(&self.document, range.start) else {
            return false;
        };
        let Some(end) = utf16_to_byte(&self.document, range.end) else {
            return false;
        };
        if let Some(marked) = &self.marked_bytes {
            if start != marked.start || end != marked.end {
                return false;
            }
            app.editor_replace(
                self.guard(),
                self.cursor.min(self.anchor)..self.cursor.max(self.anchor),
                text,
            )
        } else {
            app.editor_replace(self.guard(), start..end, text)
        }
    }

    /// Replace the current marked string and set its UTF-16 active/fixed ends.
    /// UIKit callers must treat `false` as unsupported, not silently report success.
    pub fn set_marked(&self, app: &mut impl App, text: &str, active: usize, fixed: usize) -> bool {
        let Some(active) = utf16_to_byte(text, active) else {
            return false;
        };
        let Some(fixed) = utf16_to_byte(text, fixed) else {
            return false;
        };
        app.editor_preedit(self.guard(), text, (active, fixed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fusuma::render::{Rect, Renderer};
    use fusuma::{Key, Pointer};

    struct Fake {
        text: String,
        marked: String,
        cursor: usize,
        anchor: usize,
        marked_selection: (usize, usize),
        epoch: u64,
        generation: u64,
        focused: bool,
    }

    impl Fake {
        fn new() -> Self {
            Self {
                text: "A😀xyZ".into(),
                marked: String::new(),
                cursor: 5,
                anchor: 7,
                marked_selection: (0, 0),
                epoch: 1,
                generation: 1,
                focused: true,
            }
        }
        fn matches(&self, g: EditorGuard<'_>) -> bool {
            self.focused
                && g.owner == NodeId::from_raw(1)
                && g.epoch == self.epoch
                && g.generation == self.generation
                && g.text == self.text
                && g.selection == (self.cursor, self.anchor)
                && g.preedit == self.marked
                && g.preedit_selection == self.marked_selection
        }
    }
    impl App for Fake {
        fn pointer(&mut self, _: Pointer) {}
        fn key(&mut self, _: Key) {}
        fn tick(&mut self, _: u32) -> bool {
            false
        }
        fn frame<R: Renderer>(&mut self, _: &mut R) -> Result<Option<Rect>, R::Error> {
            Ok(None)
        }
        fn editor_state(&self) -> Option<EditorState<'_>> {
            self.focused.then_some(EditorState {
                owner: NodeId::from_raw(1),
                epoch: self.epoch,
                generation: self.generation,
                text: &self.text,
                cursor: self.cursor,
                anchor: self.anchor,
                preedit: &self.marked,
                preedit_selection: self.marked_selection,
                preedit_rects: None,
                caret: None,
            })
        }
        fn editor_select(&mut self, g: EditorGuard<'_>, selection: (usize, usize)) -> bool {
            if !self.matches(g) {
                return false;
            }
            self.generation += 1;
            (self.cursor, self.anchor) = selection;
            true
        }
        fn editor_preedit(
            &mut self,
            g: EditorGuard<'_>,
            text: &str,
            selection: (usize, usize),
        ) -> bool {
            if !self.matches(g) {
                return false;
            }
            self.generation += 1;
            self.marked = text.to_owned();
            self.marked_selection = selection;
            true
        }
        fn editor_replace(&mut self, g: EditorGuard<'_>, range: Range<usize>, text: &str) -> bool {
            if !self.matches(g) || self.text.get(range.clone()).is_none() {
                return false;
            }
            self.generation += 1;
            self.text.replace_range(range.clone(), text);
            self.cursor = range.start + text.len();
            self.anchor = self.cursor;
            self.marked.clear();
            self.marked_selection = (0, 0);
            true
        }
    }

    #[test]
    fn utf16_boundaries_refuse_surrogate_and_invalid_utf8_byte_splits() {
        assert_eq!(utf16_to_byte("A😀e\u{301}", 1), Some(1));
        assert_eq!(utf16_to_byte("A😀e\u{301}", 2), None);
        assert_eq!(utf16_to_byte("A😀e\u{301}", 3), Some(5));
        assert_eq!(utf16_to_byte("A😀", 4), None);
        assert_eq!(byte_to_utf16("A😀", 2), None);
        assert_eq!(byte_to_utf16("A😀", 5), Some(3));
    }

    #[test]
    fn virtual_composition_replaces_selection_and_commits_once() {
        let mut app = Fake::new();
        let before = Snapshot::capture(&app).unwrap();
        assert!(before.set_marked(&mut app, "日😀", 3, 0));
        let marked = Snapshot::capture(&app).unwrap();
        assert_eq!(marked.document(), "A😀日😀Z");
        assert_eq!(marked.marked_range(), Some(3..6));
        assert_eq!(marked.selection(), Some((6, 3)));
        assert!(!marked.select(&mut app, 5, 3), "surrogate split");
        assert!(!marked.replace(&mut app, 2..6, "wrong"), "cross-boundary");
        assert!(
            !marked.replace(&mut app, 3..4, "wrong"),
            "partial marked text"
        );
        assert!(marked.replace(&mut app, 3..6, "日😀"));
        assert_eq!(app.text, "A😀日😀Z");
        assert!(!marked.replace(&mut app, 3..6, "日😀"), "stale commit");
    }

    #[test]
    fn marked_backspace_updates_preedit_without_deleting_committed_selection() {
        let mut app = Fake::new();
        let before = Snapshot::capture(&app).unwrap();
        assert!(before.set_marked(&mut app, "日😀", 3, 3));
        let marked = Snapshot::capture(&app).unwrap();
        assert!(marked.set_marked(&mut app, "日", 1, 1));
        assert_eq!(app.text, "A😀xyZ");
        assert_eq!(Snapshot::capture(&app).unwrap().document(), "A😀日Z");
        assert!(!marked.set_marked(&mut app, "", 0, 0), "stale backspace");
        let remaining = Snapshot::capture(&app).unwrap();
        assert!(remaining.set_marked(&mut app, "", 0, 0));
        assert_eq!(
            app.text, "A😀xyZ",
            "cancelling marked text preserves selection"
        );
        assert_eq!(Snapshot::capture(&app).unwrap().selection(), Some((3, 5)));
    }

    #[test]
    fn stale_focus_and_selection_refuse_transactions() {
        let mut app = Fake::new();
        let snap = Snapshot::capture(&app).unwrap();
        assert_eq!(snap.selection(), Some((3, 5)));
        assert!(!snap.select(&mut app, 2, 1));
        app.epoch += 1;
        assert!(!snap.replace(&mut app, 3..5, "x"));
        assert!(!snap.set_marked(&mut app, "abc", 1, 1));
        app.focused = false;
        assert!(Snapshot::capture(&app).is_none());
    }

    #[test]
    fn marked_selection_changes_do_not_change_committed_text() {
        let mut app = Fake::new();
        let snap = Snapshot::capture(&app).unwrap();
        assert!(snap.set_marked(&mut app, "a😀b", 4, 4));
        let marked = Snapshot::capture(&app).unwrap();
        assert!(marked.select(&mut app, 4, 7));
        assert_eq!(app.marked_selection, (1, 6));
        assert_eq!(app.text, "A😀xyZ");
        assert!(!marked.select(&mut app, 3, 3), "stale marked selection");
    }
}

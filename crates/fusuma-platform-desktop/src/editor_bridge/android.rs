//! Bounded Android `InputConnection` translation, not a native input view.
//!
//! Android offsets count UTF-16 code units; the editor guard uses UTF-8 bytes.
//! Each operation returns a guarded request, **not** an acknowledgement. A
//! native adapter must serialize requests, wait asynchronously for the response,
//! then send `updateSelection`/resync on the UI thread. Unsupported cases return
//! `None`, including an empty composing span (not representable by this editor),
//! selections outside a marked span and cursor positions beyond its edges.
//! Never install this as a default `InputConnection` until those cases, focus,
//! lifecycle, batch edits, hardware-key deduplication, and JNI are implemented.
//!
//! Cursor semantics follow Android SDK `InputConnection#setComposingText` and
//! `#commitText`: positive values are relative to the inserted end minus one;
//! zero and negative values are relative to its start.

use std::ops::Range;

use super::{Request, Snapshot};

fn to_utf16(text: &str, byte: usize) -> Option<usize> {
    Some(text.get(..byte)?.encode_utf16().count())
}

fn to_byte(text: &str, offset: usize) -> Option<usize> {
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

/// Validated point-in-time Android document derived from an app-thread snapshot.
/// Its offsets can become stale immediately after unrelated input or a focus change.
#[derive(Clone, Debug)]
pub struct Document {
    snapshot: Snapshot,
    text: String,
    selection: (usize, usize),
    marked: Option<Range<usize>>,
}

impl Document {
    /// Form the virtual document, refusing invalid UTF-8 byte boundaries.
    #[must_use]
    pub fn new(snapshot: Snapshot) -> Option<Self> {
        let (active, fixed) = snapshot.selection;
        let lo = active.min(fixed);
        let hi = active.max(fixed);
        let prefix = snapshot.text.get(..lo)?;
        let suffix = snapshot.text.get(hi..)?;
        snapshot.preedit.get(..snapshot.preedit_selection.0)?;
        snapshot.preedit.get(..snapshot.preedit_selection.1)?;
        let (text, selection, marked) = if snapshot.preedit.is_empty() {
            if snapshot.preedit_selection != (0, 0) {
                return None;
            }
            (snapshot.text.clone(), (active, fixed), None)
        } else {
            let mut text = String::new();
            text.push_str(prefix);
            text.push_str(&snapshot.preedit);
            let end = text.len();
            text.push_str(suffix);
            let active = lo.checked_add(snapshot.preedit_selection.0)?;
            let fixed = lo.checked_add(snapshot.preedit_selection.1)?;
            (text, (active, fixed), Some(lo..end))
        };
        Some(Self {
            snapshot,
            text,
            selection,
            marked,
        })
    }

    /// The virtual UTF-8 text represented by this point-in-time snapshot.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Active and fixed selection ends in UTF-16 code units.
    #[must_use]
    pub fn selection(&self) -> Option<(usize, usize)> {
        Some((
            to_utf16(&self.text, self.selection.0)?,
            to_utf16(&self.text, self.selection.1)?,
        ))
    }

    /// Composing range in UTF-16 code units, or `None` when there is no span.
    #[must_use]
    pub fn composing_range(&self) -> Option<Range<usize>> {
        let range = self.marked.as_ref()?;
        Some(to_utf16(&self.text, range.start)?..to_utf16(&self.text, range.end)?)
    }

    /// Translate `setSelection`. Invalid UTF-16 and selections outside the
    /// composing span are refused; the app further checks grapheme boundaries.
    #[must_use]
    pub fn select(&self, active: usize, fixed: usize) -> Option<Request> {
        let active = to_byte(&self.text, active)?;
        let fixed = to_byte(&self.text, fixed)?;
        if let Some(marked) = &self.marked {
            if !(marked.start..=marked.end).contains(&active)
                || !(marked.start..=marked.end).contains(&fixed)
            {
                return None;
            }
            Some(Request::Preedit {
                expected: self.snapshot.clone(),
                text: self.snapshot.preedit.clone(),
                selection: (active - marked.start, fixed - marked.start),
            })
        } else {
            Some(Request::Select {
                expected: self.snapshot.clone(),
                selection: (active, fixed),
            })
        }
    }

    /// Translate a nonempty `setComposingText` to a guarded request.
    /// The editor cannot express a cursor outside the composing span or an
    /// empty composing span; those requests are refused without mutation.
    #[must_use]
    pub fn compose(&self, text: &str, new_cursor_position: i32) -> Option<Request> {
        if text.is_empty() {
            return None;
        }
        let length = i64::try_from(text.encode_utf16().count()).ok()?;
        let pos = i64::from(new_cursor_position);
        let units = if pos > 0 {
            length.checked_add(pos)?.checked_sub(1)?
        } else {
            pos
        };
        let byte = to_byte(text, usize::try_from(units).ok()?)?;
        Some(Request::Preedit {
            expected: self.snapshot.clone(),
            text: text.to_owned(),
            selection: (byte, byte),
        })
    }

    /// Translate `commitText` only when the requested final caret is exactly
    /// at the inserted end. The guarded editor replacement sets it there.
    #[must_use]
    pub fn commit(&self, text: &str, new_cursor_position: i32) -> Option<Request> {
        if new_cursor_position != 1 {
            return None;
        }
        Some(Request::Replace {
            expected: self.snapshot.clone(),
            range: self.snapshot.selection.0.min(self.snapshot.selection.1)
                ..self.snapshot.selection.0.max(self.snapshot.selection.1),
            text: text.to_owned(),
        })
    }

    /// Translate `finishComposingText` only when committing cannot move the
    /// caret. `None` also covers no active composition: a caller must not
    /// mistake unsupported/no-op for an app-thread acknowledgement.
    #[must_use]
    pub fn finish(&self) -> Option<Request> {
        let end = self.snapshot.preedit.len();
        if self.marked.is_none() || self.snapshot.preedit_selection != (end, end) {
            return None;
        }
        self.commit(&self.snapshot.preedit, 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fusuma::NodeId;

    fn snapshot() -> Snapshot {
        Snapshot {
            owner: NodeId::from_raw(1),
            epoch: 1,
            generation: 1,
            text: "A😀B".into(),
            selection: (5, 1),
            preedit: "文😀".into(),
            preedit_selection: (3, 3),
            caret: None,
        }
    }

    #[test]
    fn virtual_document_retains_selection_direction_and_utf16() {
        let d = Document::new(snapshot()).unwrap();
        assert_eq!(d.text(), "A文😀B");
        assert_eq!(d.selection(), Some((2, 2)));
        assert_eq!(d.composing_range(), Some(1..4));
        assert!(d.select(3, 2).is_none()); // splits surrogate pair
        assert!(d.select(0, 2).is_none()); // outside composition
        match d.select(4, 1).unwrap() {
            Request::Preedit { selection, .. } => assert_eq!(selection, (7, 0)),
            _ => panic!("wrong operation"),
        }
    }

    #[test]
    fn composing_cursor_and_commit_are_fail_closed() {
        let d = Document::new(snapshot()).unwrap();
        assert!(d.compose("", 1).is_none());
        assert!(d.compose("😀", 2).is_none());
        assert!(d.compose("😀", -1).is_none());
        match d.compose("😀", 0).unwrap() {
            Request::Preedit { selection, .. } => assert_eq!(selection, (0, 0)),
            _ => panic!("wrong operation"),
        }
        match d.compose("😀", 1).unwrap() {
            Request::Preedit { selection, .. } => assert_eq!(selection, (4, 4)),
            _ => panic!("wrong operation"),
        }
        assert!(d.commit("x", 0).is_none());
        assert!(d.finish().is_none());
        match d.commit("x", 1).unwrap() {
            Request::Replace { range, text, .. } => {
                assert_eq!(range, 1..5);
                assert_eq!(text, "x");
            }
            _ => panic!("wrong operation"),
        }
    }

    #[test]
    fn finish_preserves_guard_and_only_commits_an_end_caret() {
        let mut s = snapshot();
        s.preedit_selection = (s.preedit.len(), s.preedit.len());
        let d = Document::new(s.clone()).unwrap();
        match d.finish().unwrap() {
            Request::Replace {
                expected,
                range,
                text,
            } => {
                assert_eq!(expected, s);
                assert_eq!(range, 1..5);
                assert_eq!(text, "文😀");
            }
            _ => panic!("wrong operation"),
        }
        s.preedit.clear();
        s.preedit_selection = (0, 0);
        assert!(Document::new(s).unwrap().finish().is_none());
    }

    #[test]
    fn bad_byte_offsets_never_produce_a_document() {
        let mut s = snapshot();
        s.selection = (2, 1);
        assert!(Document::new(s).is_none());
        let mut s = snapshot();
        s.preedit_selection = (4, 0);
        assert!(Document::new(s).is_none());
    }
}

//! A single-line text field: typing, the cursor, a selection, and the pieces an input method and a clipboard
//! need. The text lives inline (no allocator), so a field holds at most [`INPUT_CAP`] bytes.

use fusuma_render::{Point, Rect, Renderer, TextStyle};
use unicode_segmentation::UnicodeSegmentation;

use crate::paint::centred;
use crate::theme::{TextRole, Theme};
use crate::tree::{Action, ActionKind, Flags, Kind, NodeId, Tree};

/// How many bytes of text a text field keeps: 64, or 250 with the `long-text` feature (every widget of the tree
/// takes the room of the biggest, so a chip keeps the small one). Longer text typed or pasted is cut at a character
/// boundary.
pub const INPUT_CAP: usize = if cfg!(feature = "long-text") { 250 } else { 64 };

/// Text stored inline, like `SmallText` but long enough for a name, a search or a Wi-Fi password.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputText {
    len: u8,
    buf: [u8; INPUT_CAP],
}

impl InputText {
    /// No text.
    pub const EMPTY: Self = Self {
        len: 0,
        buf: [0; INPUT_CAP],
    };

    /// Text from `s`, cut at a character boundary to [`INPUT_CAP`] bytes.
    #[must_use]
    pub fn new(s: &str) -> Self {
        let mut t = Self::EMPTY;
        t.set(s);
        t
    }

    /// Replaces the text.
    pub fn set(&mut self, s: &str) {
        let end = cut(s, INPUT_CAP);
        self.buf[..end].copy_from_slice(&s.as_bytes()[..end]);
        self.len = end as u8;
    }

    /// The text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..usize::from(self.len)]).unwrap_or("")
    }

    /// Whether there is no text.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Inserts as much of `s` as fits at byte `at` (a character boundary), returns the bytes inserted.
    fn insert(&mut self, at: usize, s: &str) -> usize {
        let len = usize::from(self.len);
        let at = at.min(len);
        let room = INPUT_CAP - len;
        let n = cut(s, room);
        self.buf.copy_within(at..len, at + n);
        self.buf[at..at + n].copy_from_slice(&s.as_bytes()[..n]);
        self.len = (len + n) as u8;
        n
    }

    /// Removes the bytes `from..to`.
    fn remove(&mut self, from: usize, to: usize) {
        let len = usize::from(self.len);
        let (from, to) = (from.min(len), to.min(len));
        if from >= to {
            return;
        }
        self.buf.copy_within(to..len, from);
        self.len = (len - (to - from)) as u8;
    }
}

/// The longest prefix of `s` of at most `max` bytes that ends on a character boundary.
fn cut(s: &str, max: usize) -> usize {
    let mut end = s.len().min(max);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    end
}

/// A command that edits the field with the focus. Typed characters are not commands: they arrive as text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    /// Delete the selection, or the extended grapheme before the cursor.
    Backspace,
    /// Delete the selection, or the extended grapheme after the cursor.
    Delete,
    /// Move the cursor one extended grapheme left; `true` extends the selection (Shift held).
    Left(bool),
    /// Move the cursor one extended grapheme right; `true` extends the selection.
    Right(bool),
    /// Move the cursor to the start; `true` extends the selection.
    Home(bool),
    /// Move the cursor to the end; `true` extends the selection.
    End(bool),
    /// Select all the text.
    SelectAll,
    /// Move the cursor to the start of the previous word; `true` extends the selection (Ctrl+Left).
    WordLeft(bool),
    /// Move the cursor to the end of the next word; `true` extends the selection (Ctrl+Right).
    WordRight(bool),
    /// A line break (Enter in a text area).
    Newline,
    /// Move the cursor up a line, to the same column or the end of a shorter line; `true` extends the selection. Only in a text
    /// area.
    Up(bool),
    /// Move the cursor down a line, the same way.
    Down(bool),
    /// Take back the last edit or run of edits (Ctrl+Z).
    Undo,
    /// Put back what an undo took back (Ctrl+Y, or Ctrl+Shift+Z).
    Redo,
}

/// Grapheme boundaries are computed over the whole field, including context on either side.
fn floor_boundary(s: &str, at: usize) -> usize {
    if at >= s.len() {
        return s.len();
    }
    s.grapheme_indices(true)
        .map(|(i, _)| i)
        .take_while(|&i| i <= at)
        .last()
        .unwrap_or(0)
}

fn ceil_boundary(s: &str, at: usize) -> usize {
    let at = at.min(s.len());
    s.grapheme_indices(true)
        .map(|(i, _)| i)
        .find(|&i| i >= at)
        .unwrap_or(s.len())
}

fn prev_boundary(s: &str, at: usize) -> usize {
    let at = at.min(s.len());
    s.grapheme_indices(true)
        .map(|(i, _)| i)
        .take_while(|&i| i < at)
        .last()
        .unwrap_or(0)
}

fn next_boundary(s: &str, at: usize) -> usize {
    let at = at.min(s.len());
    s.grapheme_indices(true)
        .map(|(i, _)| i)
        .find(|&i| i > at)
        .unwrap_or(s.len())
}

/// Selection spans in the coordinate system of the separately painted composition runs.
/// Each run is bounded to the same four spans used by the ordinary field painter.
fn composition_selection_spans<M: fusuma_render::Measure>(
    r: &M,
    text: &str,
    style: &TextStyle,
    preedit: &str,
    cursor: usize,
    selected: core::ops::Range<usize>,
    out: &mut dyn FnMut(i32, i32),
) {
    let (lo, hi) = (selected.start, selected.end);
    let mut emit = |part: &str, a: usize, b: usize, offset: i32| {
        let mut count = 0;
        r.selection_spans(part, style, a, b, &mut |left, right| {
            if count < 4 {
                out(left.saturating_add(offset), right.saturating_add(offset));
                count += 1;
            }
        });
    };
    if preedit.is_empty() {
        emit(text, lo, hi, 0);
        return;
    }
    let cursor = cursor.min(text.len());
    if lo < cursor {
        emit(&text[..cursor], lo, hi.min(cursor), 0);
    }
    if hi > cursor {
        let prefix = r.measure_text(&text[..cursor], style).w;
        let preedit = r.measure_text(preedit, style).w;
        let offset = i32::try_from(prefix.saturating_add(preedit)).unwrap_or(i32::MAX);
        emit(
            &text[cursor..],
            lo.saturating_sub(cursor),
            hi - cursor,
            offset,
        );
    }
}

/// Characters a field refuses: control characters (a tab, a bell), and a newline unless it is a text area's.
fn allowed(c: char, multiline: bool) -> bool {
    !c.is_control() || (multiline && c == '\n')
}

/// Where the line that holds byte `at` of `s` starts and ends (without its break).
fn line_bounds(s: &str, at: usize) -> (usize, usize) {
    let at = at.min(s.len());
    let start = s[..at].rfind('\n').map_or(0, |i| i + 1);
    let end = s[at..].find('\n').map_or(s.len(), |i| at + i);
    (start, end)
}

/// Which line (counted from 0) holds byte `at`, and how many extended graphemes precede it in that line.
fn line_and_column(s: &str, at: usize) -> (usize, usize) {
    let at = at.min(s.len());
    let line = s[..at].bytes().filter(|b| *b == b'\n').count();
    let (start, _) = line_bounds(s, at);
    (line, s[start..at].graphemes(true).count())
}

/// The byte at `column` graphemes into the line that starts at `start`, or the end of that line if it is shorter.
fn byte_at_column(s: &str, start: usize, column: usize) -> usize {
    let (_, end) = line_bounds(s, start);
    let mut at = start;
    for _ in 0..column {
        if at >= end {
            break;
        }
        at = next_boundary(s, at);
    }
    at.min(end)
}

impl Edit {
    /// This move towards the right when `right`, else as it is (a left move).
    pub(crate) const fn towards(self, right: bool) -> Self {
        match (self, right) {
            (Self::Left(x), true) => Self::Right(x),
            (e, _) => e,
        }
    }
}

/// The exact independent text runs drawn by a single-line input. Offsets in
/// `starts` are byte offsets in the virtual document, not the committed text.
struct EditorLine<'a> {
    runs: [&'a str; 3],
    starts: [usize; 3],
    origins: [i32; 3],
    top: i32,
    height: u32,
    caret_top: i32,
    caret_height: u32,
    field: Rect,
    style: TextStyle,
}

impl EditorLine<'_> {
    fn boundary(&self, at: usize) -> bool {
        let mut bytes = [0u8; INPUT_CAP * 2];
        let mut len = 0;
        for run in self.runs {
            let end = len + run.len();
            if end > bytes.len() {
                return false;
            }
            bytes[len..end].copy_from_slice(run.as_bytes());
            len = end;
        }
        let Ok(text) = core::str::from_utf8(&bytes[..len]) else {
            return false;
        };
        at <= len && floor_boundary(text, at) == at
    }
}

impl<const N: usize> Tree<N> {
    pub(crate) fn focused_input_public(&self) -> Option<usize> {
        self.focused_input()
    }

    fn input_index(&self, id: NodeId) -> Option<usize> {
        let i = self.slot(id)?;
        matches!(self.nodes[i].kind, Kind::TextInput { .. }).then_some(i)
    }

    /// The text field with the focus, if the focus is on one.
    fn focused_input(&self) -> Option<usize> {
        let i = self.focus.and_then(|id| self.slot(id))?;
        (matches!(self.nodes[i].kind, Kind::TextInput { .. })
            && !self.nodes[i].disabled_eff
            && !self.blocked(i))
        .then_some(i)
    }

    /// Whether the focus is on a text field, so that typing and the edit keys mean something. A platform
    /// uses this to enable an input method.
    #[must_use]
    pub fn wants_text(&self) -> bool {
        self.focused_input().is_some()
    }

    /// The part of the focused text field where the next character will appear, for placing an input
    /// method's candidate window; `None` when no field has the focus. As of the last layout.
    #[must_use]
    pub const fn text_cursor(&self) -> Option<Rect> {
        self.caret
    }

    /// The selected text of the focused field, for a clipboard copy or cut; `None` when nothing is selected.
    #[must_use]
    pub fn selected_text(&self) -> Option<&str> {
        let i = self.focused_input()?;
        let Kind::TextInput {
            text,
            cursor,
            anchor,
            ..
        } = &self.nodes[i].kind
        else {
            return None;
        };
        let (a, b) = (
            usize::from(*cursor.min(anchor)),
            usize::from(*cursor.max(anchor)),
        );
        (a != b).then(|| &text.as_str()[a..b])
    }

    /// Snapshot of the focused editor. The text excludes the uncommitted preedit.
    #[must_use]
    pub fn editor_state(&self) -> Option<crate::EditorState<'_>> {
        let i = self.focused_input()?;
        let Kind::TextInput {
            text,
            cursor,
            anchor,
            ..
        } = &self.nodes[i].kind
        else {
            return None;
        };
        Some(crate::EditorState {
            owner: self.id_of(i),
            epoch: self.editor_epoch,
            generation: self.editor_generation?,
            text: text.as_str(),
            cursor: usize::from(*cursor),
            anchor: usize::from(*anchor),
            preedit: self.preedit.as_str(),
            preedit_selection: (
                usize::from(self.preedit_selection.0),
                usize::from(self.preedit_selection.1),
            ),
            preedit_rects: self
                .preedit_rect_count
                .map(|n| &self.preedit_rects[..usize::from(n)]),
            caret: self.caret,
        })
    }

    fn editor_guard_matches(&self, guard: crate::EditorGuard<'_>) -> bool {
        self.editor_state().is_some_and(|s| {
            s.owner == guard.owner
                && s.epoch == guard.epoch
                && s.generation == guard.generation
                && s.text == guard.text
                && (s.cursor, s.anchor) == guard.selection
                && s.preedit == guard.preedit
                && s.preedit_selection == guard.preedit_selection
        })
    }

    // Do not answer from stale layout or a different focus session. The caller
    // must use the same renderer and theme as the last successful layout.
    fn editor_line<M: fusuma_render::Measure>(
        &self,
        measure: &M,
        theme: &Theme,
        guard: crate::EditorGuard<'_>,
    ) -> Option<EditorLine<'_>> {
        if !self.editor_guard_matches(guard)
            || self.pending_focus.is_some()
            || self.pending_click.is_some()
            || self.disabled_dirty
            || self.measure_all
            || self.root.is_none_or(|root| {
                self.nodes[usize::from(root)]
                    .sub
                    .has(Flags::LAYOUT | Flags::PLACE)
            })
            || self.caret.is_none()
        {
            return None;
        }
        let i = self.focused_input()?;
        let Kind::TextInput {
            text,
            cursor,
            anchor,
            rows: 0,
            ..
        } = &self.nodes[i].kind
        else {
            return None;
        };
        let s = text.as_str();
        let marked = self.preedit.as_str();
        let runs = if marked.is_empty() {
            [s, "", ""]
        } else {
            let lo = usize::from(*cursor.min(anchor));
            let hi = usize::from(*cursor.max(anchor));
            [s.get(..lo)?, marked, s.get(hi..)?]
        };
        let style = theme.text_style(TextRole::Body);
        let (shift, _) = self.input_metrics(i, measure, theme);
        let inner = self.input_inner(i, theme);
        let first = i32::try_from(i64::from(inner.x) - i64::from(shift)).ok()?;
        let second =
            first.checked_add(i32::try_from(measure.measure_text(runs[0], &style).w).ok()?)?;
        let third =
            second.checked_add(i32::try_from(measure.measure_text(runs[1], &style).w).ok()?)?;
        let height = measure.measure_text("M", &style).h;
        let top = centred(self.nodes[i].rect, fusuma_render::Size::new(0, height)).y;
        Some(EditorLine {
            runs,
            starts: [0, runs[0].len(), runs[0].len() + runs[1].len()],
            origins: [first, second, third],
            top,
            height,
            caret_top: self.caret?.y,
            caret_height: self.caret?.h,
            field: Rect::new(inner.x, self.nodes[i].rect.y, inner.w, self.nodes[i].rect.h),
            style,
        })
    }

    /// Caret for an exact virtual-document UTF-8 grapheme boundary in the
    /// focused single-line field. Geometry is in screen pixels and not clipped
    /// by ancestor scroll containers. At visually ambiguous run joins, refuses.
    #[must_use]
    pub fn editor_caret<M: fusuma_render::Measure>(
        &self,
        measure: &M,
        theme: &Theme,
        guard: crate::EditorGuard<'_>,
        at: usize,
    ) -> Option<Rect> {
        let line = self.editor_line(measure, theme, guard)?;
        if !line.boundary(at) {
            return None;
        }
        let mut x = None;
        for n in 0..3 {
            let start = line.starts[n];
            let run = line.runs[n];
            if run.is_empty() && n != 0 {
                continue;
            }
            if at < start || at > start + run.len() {
                continue;
            }
            let candidate = line.origins[n]
                .checked_add(i32::try_from(measure.caret_x(run, &line.style, at - start)).ok()?)?;
            if x.is_some_and(|previous| previous != candidate) {
                return None;
            }
            x = Some(candidate);
        }
        Some(Rect::new(x?, line.caret_top, 2, line.caret_height))
    }

    /// Selection rectangles for a virtual-document UTF-8 range. Returns the
    /// number written, or `None` for unavailable or insufficient capacity;
    /// the caller must discard the buffer on failure. Rectangles are unclipped.
    #[must_use]
    pub fn editor_range_rects<M: fusuma_render::Measure>(
        &self,
        measure: &M,
        theme: &Theme,
        guard: crate::EditorGuard<'_>,
        range: core::ops::Range<usize>,
        out: &mut [Rect],
    ) -> Option<usize> {
        let line = self.editor_line(measure, theme, guard)?;
        if range.start > range.end || !line.boundary(range.start) || !line.boundary(range.end) {
            return None;
        }
        let mut count = 0usize;
        let mut failed = false;
        for n in 0..3 {
            let start = line.starts[n];
            let run = line.runs[n];
            let lo = range.start.max(start);
            let hi = range.end.min(start + run.len());
            if lo >= hi {
                continue;
            }
            measure.selection_spans(
                run,
                &line.style,
                lo - start,
                hi - start,
                &mut |left, right| {
                    let rect = line.origins[n]
                        .checked_add(left)
                        .zip(u32::try_from(i64::from(right) - i64::from(left)).ok());
                    if let Some((x, width)) = rect
                        && count < out.len()
                    {
                        out[count] = Rect::new(x, line.top, width, line.height);
                        count += 1;
                    } else {
                        failed = true;
                    }
                },
            );
        }
        (!failed).then_some(count)
    }

    /// Nearest virtual-document UTF-8 grapheme boundary to a screen point.
    /// Refuses points outside the input and ambiguous equal-distance answers.
    #[must_use]
    pub fn editor_hit_test<M: fusuma_render::Measure>(
        &self,
        measure: &M,
        theme: &Theme,
        guard: crate::EditorGuard<'_>,
        point: Point,
    ) -> Option<usize> {
        let line = self.editor_line(measure, theme, guard)?;
        if !line.field.contains(point) {
            return None;
        }
        // Consider every grapheme boundary, not just `index_at`: some renderers
        // return a scalar inside a cluster, and different bidi runs may overlap.
        let mut best: Option<(usize, i64)> = None;
        let mut ambiguous = false;
        for n in 0..3 {
            let run = line.runs[n];
            if run.is_empty() && n != 0 {
                continue;
            }
            for at in run
                .grapheme_indices(true)
                .map(|(i, _)| i)
                .chain(core::iter::once(run.len()))
            {
                let virtual_at = line.starts[n] + at;
                if !line.boundary(virtual_at) {
                    continue;
                }
                let x =
                    i64::from(line.origins[n]) + i64::from(measure.caret_x(run, &line.style, at));
                let distance = (x - i64::from(point.x)).abs();
                match best {
                    None => {
                        best = Some((virtual_at, distance));
                        ambiguous = false;
                    }
                    Some((_, d)) if distance < d => {
                        best = Some((virtual_at, distance));
                        ambiguous = false;
                    }
                    Some((old, d)) if distance == d && old != virtual_at => {
                        ambiguous = true;
                    }
                    _ => {}
                }
            }
        }
        if ambiguous {
            None
        } else {
            best.map(|(at, _)| at)
        }
    }

    /// Select exact grapheme-boundary UTF-8 byte offsets, or refuse a stale request.
    pub fn editor_select(
        &mut self,
        guard: crate::EditorGuard<'_>,
        selection: (usize, usize),
    ) -> bool {
        if !self.editor_guard_matches(guard)
            || selection.0 > guard.text.len()
            || selection.1 > guard.text.len()
            || floor_boundary(guard.text, selection.0) != selection.0
            || floor_boundary(guard.text, selection.1) != selection.1
            || !guard.preedit.is_empty()
        {
            return false;
        }
        let Some(i) = self.focused_input() else {
            return false;
        };
        let Kind::TextInput { cursor, anchor, .. } = &mut self.nodes[i].kind else {
            return false;
        };
        (*cursor, *anchor) = (selection.0 as u8, selection.1 as u8);
        self.invalidate_editor();
        self.history.break_run();
        self.request(i, Flags::LAYOUT | Flags::PAINT);
        true
    }

    /// Atomically replace an exact grapheme-boundary range without truncation.
    pub fn editor_replace(
        &mut self,
        guard: crate::EditorGuard<'_>,
        range: core::ops::Range<usize>,
        text: &str,
    ) -> bool {
        if !self.editor_guard_matches(guard)
            || range.start > range.end
            || range.end > guard.text.len()
            || floor_boundary(guard.text, range.start) != range.start
            || floor_boundary(guard.text, range.end) != range.end
        {
            return false;
        }
        let Some(i) = self.focused_input() else {
            return false;
        };
        let multiline = matches!(self.nodes[i].kind, Kind::TextInput { rows, .. } if rows > 0);
        if text.len() > INPUT_CAP
            || text.chars().any(|c| !allowed(c, multiline))
            || guard.text.len() - (range.end - range.start) + text.len() > INPUT_CAP
        {
            return false;
        }
        self.history.break_run();
        self.record(i, crate::textedit::Group::Typing);
        let Kind::TextInput { cursor, anchor, .. } = &mut self.nodes[i].kind else {
            return false;
        };
        (*anchor, *cursor) = (range.start as u8, range.end as u8);
        self.type_text(text);
        true
    }

    /// Set marked text and its active/fixed grapheme-boundary UTF-8 offsets.
    /// Multiline marked text is refused until the text-area painter supports it.
    pub fn editor_preedit(
        &mut self,
        guard: crate::EditorGuard<'_>,
        text: &str,
        selection: (usize, usize),
    ) -> bool {
        if !self.editor_guard_matches(guard)
            || selection.0 > text.len()
            || selection.1 > text.len()
            || floor_boundary(text, selection.0) != selection.0
            || floor_boundary(text, selection.1) != selection.1
            || text.chars().any(|c| !allowed(c, false))
            || InputText::new(text).as_str() != text
        {
            return false;
        }
        let Some(i) = self.focused_input() else {
            return false;
        };
        if matches!(self.nodes[i].kind, Kind::TextInput { rows, .. } if rows > 0) {
            return false;
        }
        self.preedit = InputText::new(text);
        self.preedit_selection = (selection.0 as u8, selection.1 as u8);
        self.invalidate_editor();
        self.preedit_rect_count = None;
        self.caret = None;
        self.request(i, Flags::LAYOUT | Flags::PAINT);
        true
    }

    /// The cursor of text field `id` as a byte offset, and the other end of the selection (equal when
    /// nothing is selected).
    #[must_use]
    pub fn input_cursor(&self, id: NodeId) -> Option<(usize, usize)> {
        let i = self.input_index(id)?;
        let Kind::TextInput { cursor, anchor, .. } = self.nodes[i].kind else {
            return None;
        };
        Some((usize::from(cursor), usize::from(anchor)))
    }

    /// Moves the cursor of field `id` to byte `at` (rounded down to an extended grapheme boundary), collapsing the selection.
    /// A programmatic move cancels any active marked text in that field.
    pub fn set_input_cursor(&mut self, id: NodeId, at: usize) {
        let Some(i) = self.input_index(id) else {
            return;
        };
        if self.focus == Some(id) {
            self.invalidate_editor();
        }
        if self.focus == Some(id) && !self.preedit.is_empty() {
            self.preedit = InputText::EMPTY;
            self.preedit_selection = (0, 0);
            self.preedit_rect_count = None;
            self.caret = None;
            self.request(i, Flags::LAYOUT | Flags::PAINT);
        }
        let Kind::TextInput {
            text,
            cursor,
            anchor,
            ..
        } = &mut self.nodes[i].kind
        else {
            return;
        };
        let s = text.as_str();
        let at = floor_boundary(s, at) as u8;
        if (*cursor, *anchor) != (at, at) {
            (*cursor, *anchor) = (at, at);
            self.request(i, Flags::LAYOUT | Flags::PAINT);
        }
    }

    /// Text arrives: typed, pasted, or committed by an input method. In a text field it replaces the selection
    /// and is inserted at the cursor. Elsewhere a single space presses the focused widget, because Space is
    /// text to a keyboard and a press to a button.
    pub fn type_text(&mut self, s: &str) {
        let Some(i) = self.focused_input() else {
            if s == " " {
                self.key(crate::Key::Activate);
            }
            return;
        };
        self.invalidate_editor();
        self.preedit = InputText::EMPTY;
        self.preedit_selection = (0, 0);
        self.preedit_rect_count = None;
        let before = self.input_text_at(i);
        let multiline = matches!(self.nodes[i].kind, Kind::TextInput { rows, .. } if rows > 0);
        self.record(i, crate::textedit::Group::Typing);
        let Kind::TextInput {
            text,
            cursor,
            anchor,
            ..
        } = &mut self.nodes[i].kind
        else {
            return;
        };
        let (a, b) = (
            usize::from(*cursor.min(anchor)),
            usize::from(*cursor.max(anchor)),
        );
        text.remove(a, b);
        let mut at = a;
        for c in s.chars().filter(|&c| allowed(c, multiline)) {
            let mut one = [0u8; 4];
            at += text.insert(at, c.encode_utf8(&mut one));
        }
        let at = ceil_boundary(text.as_str(), at) as u8;
        *cursor = at;
        *anchor = at;
        self.after_edit(i, before);
    }

    /// An edit command for the focused text field. Nothing happens when no field has the focus.
    pub fn edit(&mut self, e: Edit) {
        let Some(i) = self.focused_input() else {
            return;
        };
        self.invalidate_editor();
        self.preedit = InputText::EMPTY;
        self.preedit_selection = (0, 0);
        self.preedit_rect_count = None;
        let before = self.input_text_at(i);
        if matches!(e, Edit::Undo | Edit::Redo) {
            if self.undo_redo(e == Edit::Redo) {
                self.after_edit(i, before);
            }
            return;
        }
        if matches!(e, Edit::Backspace | Edit::Delete) {
            self.record(i, crate::textedit::Group::Deleting);
        } else if e == Edit::Newline
            && matches!(self.nodes[i].kind, Kind::TextInput { rows, .. } if rows > 0)
        {
            // A line break is typing: it joins the run of typing and is taken back with it.
            self.record(i, crate::textedit::Group::Typing);
        } else {
            // A move or a selection ends a run of typing.
            self.history.break_run();
        }
        let Kind::TextInput {
            text,
            cursor,
            anchor,
            rows,
            ..
        } = &mut self.nodes[i].kind
        else {
            return;
        };
        let len = text.as_str().len();
        let multiline = *rows > 0;
        let (c, a) = (usize::from(*cursor), usize::from(*anchor));
        let (lo, hi) = (c.min(a), c.max(a));
        // Where a move ends, and whether it keeps the other end of the selection.
        let (to, extend) = match e {
            Edit::Backspace | Edit::Delete => {
                if lo != hi {
                    text.remove(lo, hi);
                    let at = floor_boundary(text.as_str(), lo) as u8;
                    (*cursor, *anchor) = (at, at);
                } else if e == Edit::Backspace {
                    let from = prev_boundary(text.as_str(), c);
                    text.remove(from, c);
                    let at = floor_boundary(text.as_str(), from) as u8;
                    (*cursor, *anchor) = (at, at);
                } else {
                    let end = next_boundary(text.as_str(), c);
                    text.remove(c, end);
                    let at = floor_boundary(text.as_str(), c) as u8;
                    (*cursor, *anchor) = (at, at);
                }
                self.after_edit(i, before);
                return;
            }
            Edit::Left(x) => (
                if lo != hi && !x {
                    lo
                } else {
                    prev_boundary(text.as_str(), c)
                },
                x,
            ),
            Edit::Right(x) => (
                if lo != hi && !x {
                    hi
                } else {
                    next_boundary(text.as_str(), c)
                },
                x,
            ),
            Edit::WordLeft(x) => (
                floor_boundary(text.as_str(), crate::textedit::prev_word(text.as_str(), c)),
                x,
            ),
            Edit::WordRight(x) => (
                ceil_boundary(text.as_str(), crate::textedit::next_word(text.as_str(), c)),
                x,
            ),
            Edit::Undo | Edit::Redo => return,
            Edit::Newline => {
                if !multiline {
                    return;
                }
                // Replaces the selection, like typing does.
                text.remove(lo, hi);
                let n = text.insert(lo, "\n");
                let at = ceil_boundary(text.as_str(), lo + n) as u8;
                (*cursor, *anchor) = (at, at);
                self.after_edit(i, before);
                return;
            }
            Edit::Up(x) | Edit::Down(x) => {
                if !multiline {
                    return;
                }
                let s = text.as_str();
                let (line, column) = line_and_column(s, c);
                let up = matches!(e, Edit::Up(_));
                let to = if up {
                    if line == 0 {
                        // Already on the first line: the start of it.
                        0
                    } else {
                        let (here, _) = line_bounds(s, c);
                        let (prev, _) = line_bounds(s, here - 1);
                        byte_at_column(s, prev, column)
                    }
                } else {
                    let (_, end) = line_bounds(s, c);
                    if end >= s.len() {
                        s.len()
                    } else {
                        byte_at_column(s, end + 1, column)
                    }
                };
                (to, x)
            }
            Edit::Home(x) => (
                if multiline {
                    line_bounds(text.as_str(), c).0
                } else {
                    0
                },
                x,
            ),
            Edit::End(x) => (
                if multiline {
                    line_bounds(text.as_str(), c).1
                } else {
                    len
                },
                x,
            ),
            Edit::SelectAll => {
                (*cursor, *anchor) = (len as u8, 0);
                self.request(i, Flags::LAYOUT | Flags::PAINT);
                return;
            }
        };
        *cursor = to as u8;
        if !extend {
            *anchor = to as u8;
        }
        self.request(i, Flags::LAYOUT | Flags::PAINT);
    }

    /// An input method is composing `s` (not yet committed): it is shown at the cursor, underlined. An empty
    /// `s` ends the composition.
    pub fn set_preedit(&mut self, s: &str) {
        let Some(i) = self.focused_input() else {
            self.preedit = InputText::EMPTY;
            self.preedit_selection = (0, 0);
            self.preedit_rect_count = None;
            return;
        };
        let new = InputText::new(s);
        let end = new.as_str().len() as u8;
        if new != self.preedit || self.preedit_selection != (end, end) {
            self.invalidate_editor();
            self.preedit = new;
            self.preedit_selection = (end, end);
            self.preedit_rect_count = None;
            self.caret = None;
            self.request(i, Flags::LAYOUT | Flags::PAINT);
        }
    }

    /// The text being composed, if any.
    #[must_use]
    pub fn preedit(&self) -> &str {
        self.preedit.as_str()
    }

    fn input_text_at(&self, i: usize) -> InputText {
        match self.nodes[i].kind {
            Kind::TextInput { text, .. } => text,
            _ => InputText::EMPTY,
        }
    }

    /// Redraws a field after an edit and, if its text changed, tells the app.
    fn after_edit(&mut self, i: usize, before: InputText) {
        self.request(i, Flags::LAYOUT | Flags::PAINT);
        if self.input_text_at(i) != before {
            let source = self.id_of(i);
            self.push_action(Action {
                source,
                kind: ActionKind::TextChanged,
            });
        }
    }

    /// A press on a field puts the cursor where it landed. Composition is cancelled
    /// first: virtual-document hit testing is not yet available. The host must also
    /// end its native composition when observing this change.
    pub(crate) fn input_press(&mut self, i: usize, x: i32) {
        if matches!(self.nodes[i].kind, Kind::TextInput { .. }) {
            // A press on a different field can still cancel the current preedit
            // before focus is transferred by the event dispatcher.
            if self.focus.is_some() {
                self.invalidate_editor();
            }
            if !self.preedit.is_empty() {
                self.preedit = InputText::EMPTY;
                self.preedit_selection = (0, 0);
                self.preedit_rect_count = None;
                self.caret = None;
                self.request(i, Flags::PAINT);
            }
            let click = self.click_kind(i, x);
            self.pending_click = Some((self.id_of(i), x, click));
            self.history.break_run();
            self.request(i, Flags::LAYOUT);
        }
    }

    /// The inner area of a field: the rectangle less the padding.
    fn input_inner(&self, i: usize, theme: &Theme) -> Rect {
        let r = self.nodes[i].rect;
        let pad = i32::try_from(theme.pad_sm()).unwrap_or(0);
        Rect::new(
            r.x.saturating_add(pad),
            r.y,
            r.w.saturating_sub(theme.pad_sm().saturating_mul(2)),
            r.h,
        )
    }

    /// For a text area: the height of one line, the gap above the first, and the first line shown (scrolled so the cursor's line
    /// is the last one shown at most).
    fn area_geometry<M: fusuma_render::Measure>(
        &self,
        i: usize,
        r: &M,
        theme: &Theme,
    ) -> (u32, i32, usize) {
        let Kind::TextInput {
            text, cursor, rows, ..
        } = &self.nodes[i].kind
        else {
            return (0, 0, 0);
        };
        let style = theme.text_style(TextRole::Body);
        let pitch = r.measure_text("M", &style).h.max(1);
        let pad = i32::try_from(theme.spacing.xs).unwrap_or(0);
        let line = line_and_column(text.as_str(), usize::from(*cursor)).0;
        let first = line.saturating_sub(usize::from(*rows).saturating_sub(1));
        (pitch, pad, first)
    }

    /// How far the text is scrolled left so that the caret is in view, and the caret's x from the start of
    /// the text, in pixels.
    fn input_metrics<M: fusuma_render::Measure>(
        &self,
        i: usize,
        r: &M,
        theme: &Theme,
    ) -> (u32, u32) {
        let Kind::TextInput {
            text,
            cursor,
            anchor,
            rows,
            ..
        } = &self.nodes[i].kind
        else {
            return (0, 0);
        };
        let style = theme.text_style(TextRole::Body);
        let s = text.as_str();
        let at = usize::from(*cursor).min(s.len());
        let focused = self.focus == Some(self.id_of(i));
        // A text area measures the caret along its own line, and does not scroll sideways.
        let (from, to) = if *rows > 0 {
            line_bounds(s, at)
        } else {
            (0, s.len())
        };
        let preedit = self.preedit.as_str();
        let caret = if focused && *rows == 0 && !preedit.is_empty() {
            // Single-line composition is painted as three separately shaped runs. Its
            // caret must follow the painted prefix and preedit, not the caret of the
            // unsplit text (which differs for bidi text and ligatures).
            let insertion = usize::from(*cursor.min(anchor)).min(s.len());
            r.measure_text(&s[..insertion], &style)
                .w
                .saturating_add(r.caret_x(preedit, &style, usize::from(self.preedit_selection.0)))
        } else {
            let caret = r.caret_x(&s[from..to], &style, at - from);
            if focused {
                caret.saturating_add(r.measure_text(preedit, &style).w)
            } else {
                caret
            }
        };
        let inner = self.input_inner(i, theme).w;
        let shift = if *rows > 0 {
            0
        } else {
            caret.saturating_add(2).saturating_sub(inner)
        };
        (shift, caret)
    }

    /// At layout: puts the cursor where a press landed, and works out where the caret is.
    pub(crate) fn resolve_input<M: fusuma_render::Measure>(&mut self, r: &M, theme: &Theme) {
        if let Some((id, x, click)) = self.pending_click.take()
            && let Some(i) = self.input_index(id)
        {
            if self.focus == Some(id) {
                self.invalidate_editor();
            }
            let (shift, _) = self.input_metrics(i, r, theme);
            let style = theme.text_style(TextRole::Body);
            let inner = self.input_inner(i, theme);
            let want = i64::from(x) - i64::from(inner.x) + i64::from(shift);
            // In a text area the press also picks the line, and the search runs along that line only.
            let (pitch, pad, first) = self.area_geometry(i, r, theme);
            let py = self.pending_y;
            let rect_y = self.nodes[i].rect.y;
            let Kind::TextInput {
                text,
                cursor,
                anchor,
                rows,
                ..
            } = &mut self.nodes[i].kind
            else {
                return;
            };
            let multiline = *rows > 0;
            let s = text.as_str();
            let (lo, hi) = if multiline {
                let line = first
                    + usize::try_from(
                        ((i64::from(py) - i64::from(rect_y) - i64::from(pad)) / i64::from(pitch))
                            .max(0),
                    )
                    .unwrap_or(0);
                // The start of that line (the last one if the press is below the text).
                let mut start = 0;
                for _ in 0..line {
                    match s[start..].find('\n') {
                        Some(k) => start += k + 1,
                        None => break,
                    }
                }
                line_bounds(s, start)
            } else {
                (0, s.len())
            };
            // Ask the renderer for the nearest caret, then keep the result on a whole-field
            // grapheme boundary even when a bitmap renderer reports a scalar inside one.
            let want = want.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
            let best = floor_boundary(s, (lo + r.index_at(&s[lo..hi], &style, want)).min(hi));
            match click {
                crate::textedit::Click::Place => (*cursor, *anchor) = (best as u8, best as u8),
                crate::textedit::Click::Extend => *cursor = best as u8,
                crate::textedit::Click::Word => {
                    let (a, b) = (
                        floor_boundary(s, crate::textedit::word_start(s, best)),
                        ceil_boundary(s, crate::textedit::word_end(s, best)),
                    );
                    (*anchor, *cursor) = (a as u8, b as u8);
                }
            }
            self.request(i, Flags::PAINT);
        }
        self.caret = self.focused_input().map(|i| {
            let (shift, caret) = self.input_metrics(i, r, theme);
            let inner = self.input_inner(i, theme);
            let x = i64::from(inner.x) + i64::from(caret) - i64::from(shift);
            let x = x.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
            let h = theme.text.body.line_height.min(self.nodes[i].rect.h);
            let area = matches!(self.nodes[i].kind, Kind::TextInput { rows, .. } if rows > 0);
            let y = if area {
                // On the cursor's line, counted from the first one shown.
                let (pitch, pad, first) = self.area_geometry(i, r, theme);
                let Kind::TextInput { text, cursor, .. } = &self.nodes[i].kind else {
                    return Rect::new(x, 0, 2, h);
                };
                let line = line_and_column(text.as_str(), usize::from(*cursor)).0;
                self.nodes[i]
                    .rect
                    .y
                    .saturating_add(pad)
                    .saturating_add((pitch as usize * line.saturating_sub(first)) as i32)
            } else {
                self.nodes[i]
                    .rect
                    .y
                    .saturating_add((self.nodes[i].rect.h.saturating_sub(h) / 2) as i32)
            };
            Rect::new(x, y, 2, h)
        });
        self.preedit_rect_count = None;
        if let Some(i) = self.focused_input()
            && let Kind::TextInput {
                text,
                cursor,
                anchor,
                rows: 0,
                ..
            } = &self.nodes[i].kind
            && !self.preedit.as_str().is_empty()
        {
            let style = theme.text_style(TextRole::Body);
            let (shift, _) = self.input_metrics(i, r, theme);
            let inner = self.input_inner(i, theme);
            let start = usize::from(*cursor.min(anchor));
            let prefix = r.measure_text(&text.as_str()[..start], &style).w;
            let origin = (i64::from(inner.x) + i64::from(prefix) - i64::from(shift))
                .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
            let h = r.measure_text("M", &style).h;
            let top = centred(self.nodes[i].rect, fusuma_render::Size::new(0, h)).y;
            let (a, b) = self.preedit_selection;
            let (lo, hi) = (usize::from(a.min(b)), usize::from(a.max(b)));
            let mut count = 0usize;
            let mut overflow = false;
            if lo != hi {
                r.selection_spans(self.preedit.as_str(), &style, lo, hi, &mut |left, right| {
                    if count == self.preedit_rects.len() {
                        overflow = true;
                    } else {
                        let w =
                            u32::try_from((i64::from(right) - i64::from(left)).max(0)).unwrap_or(0);
                        self.preedit_rects[count] =
                            Rect::new(origin.saturating_add(left), top, w, h);
                        count += 1;
                    }
                });
            }
            if !overflow {
                self.preedit_rect_count = Some(count as u8);
            }
        }
    }

    /// The lines of a text area: the ones from the first shown, each on its own row, the selection behind them and the caret on
    /// its line. (The frame is drawn by [`paint_text_input`](Self::paint_text_input).)
    fn paint_text_area<R: Renderer>(
        &self,
        i: usize,
        r: &mut R,
        theme: &Theme,
    ) -> Result<(), R::Error> {
        let n = &self.nodes[i];
        let Kind::TextInput {
            text,
            cursor,
            anchor,
            placeholder,
            rows,
        } = n.kind
        else {
            return Ok(());
        };
        let c = &theme.colors;
        let rect = n.rect;
        let focused = self.focus == Some(self.id_of(i));
        let inner = self.input_inner(i, theme);
        let s = text.as_str();
        let (lo, hi) = (
            usize::from(cursor.min(anchor)),
            usize::from(cursor.max(anchor)),
        );
        let color = if n.disabled_eff {
            c.text_disabled
        } else {
            c.text
        };
        let style = theme.text_style(TextRole::Body).colored(color);
        let (pitch, pad, first) = self.area_geometry(i, r, theme);
        let top = rect.y.saturating_add(pad);
        let clip = Rect::new(inner.x, rect.y, inner.w, rect.h);
        Self::in_clip(r, clip, |r| {
            if s.is_empty() && !placeholder.is_empty() {
                let muted = theme.text_style(TextRole::Body).colored(c.text_muted);
                return r.draw_text(placeholder, Point::new(inner.x, top), &muted);
            }
            let mut start = 0usize;
            let mut line = 0usize;
            loop {
                let (_, end) = line_bounds(s, start);
                if line >= first && line < first + usize::from(rows) {
                    let y = top.saturating_add((pitch as usize * (line - first)) as i32);
                    // The selection's part of this line.
                    if focused && lo != hi && lo <= end && hi >= start {
                        let (a, b) = (lo.max(start), hi.min(end));
                        let mut spans = [(0, 0); 4];
                        let mut count = 0;
                        r.selection_spans(
                            &s[start..end],
                            &style,
                            a - start,
                            b - start,
                            &mut |l, rt| {
                                if count < spans.len() {
                                    spans[count] = (l, rt);
                                    count += 1;
                                }
                            },
                        );
                        for (k, &(l, rt)) in spans[..count].iter().enumerate() {
                            let mut w =
                                u32::try_from((i64::from(rt) - i64::from(l)).max(0)).unwrap_or(0);
                            if hi > end && k + 1 == count {
                                // The break itself is selected: a little extra so an empty line shows it.
                                w = w.saturating_add(theme.spacing.xs.max(2));
                            }
                            r.fill_rect(Rect::new(inner.x + l, y, w, pitch), 0, c.primary)?;
                        }
                    }
                    r.draw_text(&s[start..end], Point::new(inner.x, y), &style)?;
                }
                if end >= s.len() {
                    break;
                }
                start = end + 1;
                line += 1;
            }
            if focused
                && !n.disabled_eff
                && let Some(caret) = self.caret
            {
                r.fill_rect(caret, 0, c.primary)?;
            }
            Ok(())
        })
    }

    pub(crate) fn paint_text_input<R: Renderer>(
        &self,
        i: usize,
        r: &mut R,
        theme: &Theme,
    ) -> Result<(), R::Error> {
        let n = &self.nodes[i];
        let Kind::TextInput {
            text,
            cursor,
            anchor,
            placeholder,
            rows,
        } = n.kind
        else {
            return Ok(());
        };
        let c = &theme.colors;
        let rect = n.rect;
        let focused = self.focus == Some(self.id_of(i));
        let radius = theme
            .m3
            .map_or(theme.radii.md, |m| theme.m3_px(m.shape.extra_small));
        let corners = theme.corners(radius);
        corners.fill(
            r,
            rect,
            if n.disabled_eff {
                c.surface
            } else {
                c.background
            },
        )?;
        let (border, width) = if n.disabled_eff {
            (c.border, theme.border_width)
        } else if focused {
            (c.primary, theme.border_width.saturating_mul(2))
        } else if n.hovered() {
            (c.primary, theme.border_width)
        } else {
            (
                theme
                    .hooks
                    .field_border
                    .map_or(c.border_strong, |look| look(theme, n.class)),
                theme.border_width,
            )
        };
        corners.stroke(r, rect, width, border)?;
        if rows > 0 {
            return self.paint_text_area(i, r, theme);
        }
        let (shift, _) = self.input_metrics(i, r, theme);
        let inner = self.input_inner(i, theme);
        let s = text.as_str();
        let (lo, hi) = (
            usize::from(cursor.min(anchor)),
            usize::from(cursor.max(anchor)),
        );
        let color = if n.disabled_eff {
            c.text_disabled
        } else {
            c.text
        };
        let style = theme.text_style(TextRole::Body).colored(color);
        let line_h = r.measure_text("M", &style).h;
        let top = centred(rect, fusuma_render::Size::new(0, line_h)).y;
        let origin = i64::from(inner.x) - i64::from(shift);
        let at = |bytes: usize, r: &R| -> i32 {
            let w = r.measure_text(&s[..bytes], &style).w;
            (origin + i64::from(w)).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
        };
        let clip = Rect::new(inner.x, rect.y, inner.w, rect.h);
        Self::in_clip(r, clip, |r| {
            let cur = usize::from(cursor).min(s.len());
            let pre = self.preedit.as_str();
            if focused && lo != hi && pre.is_empty() {
                // During composition the prefix and suffix are shaped separately, with
                // the preedit between them. Highlight those same runs, not the old text.
                let mut spans = [(0, 0); 8];
                let mut n = 0;
                composition_selection_spans(r, s, &style, pre, cur, lo..hi, &mut |a, b| {
                    if n < spans.len() {
                        spans[n] = (a, b);
                        n += 1;
                    }
                });
                for &(a, b) in &spans[..n] {
                    let x0 = (origin + i64::from(a)).clamp(i64::from(i32::MIN), i64::from(i32::MAX))
                        as i32;
                    let w = u32::try_from((i64::from(b) - i64::from(a)).max(0)).unwrap_or(0);
                    r.fill_rect(Rect::new(x0, top, w, line_h), 0, c.primary)?;
                }
            }
            // The text, with the composition (if any) inserted at the cursor.
            if focused && !pre.is_empty() {
                // The committed selection is replaced virtually while composition is active.
                r.draw_text(&s[..lo], Point::new(at(0, r), top), &style)?;
                let px = at(lo, r);
                if let Some(count) = self.preedit_rect_count {
                    for rect in &self.preedit_rects[..usize::from(count)] {
                        r.fill_rect(*rect, 0, c.surface_raised)?;
                    }
                }
                let pw = r.measure_text(pre, &style).w;
                r.draw_text(
                    pre,
                    Point::new(px, top),
                    &theme.text_style(TextRole::Body).colored(c.primary),
                )?;
                let underline = Rect::new(
                    px,
                    top.saturating_add(line_h as i32),
                    pw,
                    theme.border_width,
                );
                r.fill_rect(underline, 0, c.primary)?;
                let tail = px.saturating_add(i32::try_from(pw).unwrap_or(0));
                r.draw_text(&s[hi..], Point::new(tail, top), &style)?;
            } else if s.is_empty() && !placeholder.is_empty() {
                let muted = theme.text_style(TextRole::Body).colored(c.text_muted);
                r.draw_text(placeholder, Point::new(at(0, r), top), &muted)?;
            } else {
                r.draw_text(s, Point::new(at(0, r), top), &style)?;
            }
            if focused
                && !n.disabled_eff
                && let Some(caret) = self.caret
            {
                r.fill_rect(caret, 0, c.primary)?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Pointer;
    use crate::tree::{CrossAlign, Length, Style};
    use fusuma_render::Probe;
    use sumie::Rgba;

    const THEME: Theme = crate::theme::BITMAP_TEST;

    fn screen() -> Rgba {
        sumie::new(300, 120).unwrap()
    }

    struct Ui {
        t: Tree<8>,
        field: NodeId,
        other: NodeId,
    }

    fn ui(initial: &str) -> Ui {
        let mut t = Tree::<8>::new();
        let root = t
            .column(
                None,
                Style::new().gap(8).padding(8).align(CrossAlign::Stretch),
            )
            .unwrap();
        let field = t.text_input(Some(root), initial).unwrap();
        let other = t
            .button(Some(root), "ok", crate::theme::ButtonVariant::Primary)
            .unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 300, 120));
        assert!(t.focus(field));
        Ui { t, field, other }
    }

    fn relayout(u: &mut Ui) {
        u.t.update(&screen(), &THEME, Rect::new(0, 0, 300, 120));
    }

    fn state(u: &Ui) -> (String, usize, usize) {
        let (c, a) = u.t.input_cursor(u.field).unwrap();
        (u.t.text(u.field).unwrap().to_owned(), c, a)
    }

    #[test]
    fn virtual_document_geometry_uses_painted_runs_and_rejects_stale_requests() {
        let mut u = ui("abXcd");
        u.t.set_input_cursor(u.field, 3);
        u.t.edit(Edit::Left(true));
        let epoch = u.t.editor_state().unwrap().epoch;
        let before = crate::EditorGuard {
            owner: u.field,
            epoch,
            generation: u.t.editor_state().unwrap().generation,
            text: "abXcd",
            selection: (2, 3),
            preedit: "",
            preedit_selection: (0, 0),
        };
        assert!(u.t.editor_preedit(before, "éz", (2, 2)));
        let marked = crate::EditorGuard {
            owner: u.field,
            epoch,
            generation: u.t.editor_state().unwrap().generation,
            text: "abXcd",
            selection: (2, 3),
            preedit: "éz",
            preedit_selection: (2, 2),
        };
        let renderer = screen();
        assert!(
            u.t.editor_caret(&renderer, &THEME, marked, 4).is_none(),
            "dirty layout"
        );
        u.t.update(&renderer, &THEME, Rect::new(0, 0, 300, 120));
        assert!(
            u.t.editor_caret(&renderer, &THEME, before, 2).is_none(),
            "stale guard"
        );
        assert!(
            u.t.editor_caret(&renderer, &THEME, marked, 3).is_none(),
            "split UTF-8 scalar"
        );
        let caret = u.t.editor_caret(&renderer, &THEME, marked, 4).unwrap();
        assert_eq!(caret, u.t.text_cursor().unwrap());
        let mut rects = [Rect::new(0, 0, 0, 0); 4];
        assert!(
            u.t.editor_range_rects(&renderer, &THEME, marked, 2..4, &mut [])
                .is_none()
        );
        assert_eq!(
            u.t.editor_range_rects(&renderer, &THEME, marked, 2..4, &mut rects),
            Some(1)
        );
        assert!(rects[0].w > 0);
        assert_eq!(
            u.t.editor_hit_test(&renderer, &THEME, marked, Point::new(caret.x, caret.y)),
            Some(4)
        );
        assert!(
            u.t.editor_hit_test(&renderer, &THEME, marked, Point::new(-100, -100))
                .is_none()
        );
        assert!(u.t.focus(u.other));
        assert!(u.t.editor_caret(&renderer, &THEME, marked, 4).is_none());
    }

    #[test]
    fn editor_transactions_reject_stale_focus_invalid_boundaries_and_partial_input() {
        let mut u = ui("a\u{301}🙂z");
        let s = u.t.editor_state().unwrap();
        let epoch = s.epoch;
        let original = "a\u{301}🙂z";
        let len = original.len();
        let guard = crate::EditorGuard {
            owner: u.field,
            epoch,
            generation: u.t.editor_state().unwrap().generation,
            text: original,
            selection: (len, len),
            preedit: "",
            preedit_selection: (0, 0),
        };
        assert!(!u.t.editor_select(guard, (1, 0)), "inside a grapheme");
        assert!(!u.t.editor_replace(guard, 1..3, "x"));
        assert!(
            !u.t.editor_replace(guard, 0..3, "\n"),
            "single-line control"
        );
        assert!(
            !u.t.editor_replace(guard, 0..0, &"x".repeat(INPUT_CAP)),
            "no partial insertion"
        );
        assert_eq!(u.t.editor_state().unwrap().text, original);
        assert!(u.t.editor_select(guard, (3, 0)));
        assert!(!u.t.editor_replace(guard, 0..3, "x"), "old selection");
        let selected = crate::EditorGuard {
            generation: u.t.editor_state().unwrap().generation,
            selection: (3, 0),
            ..guard
        };
        assert!(u.t.editor_replace(selected, 0..3, "é"));
        assert_eq!(u.t.editor_state().unwrap().text, "é🙂z");
        u.t.edit(Edit::Undo);
        assert_eq!(u.t.editor_state().unwrap().text, original);
        assert!(u.t.focus(u.other));
        assert!(u.t.editor_state().is_none());
        assert!(!u.t.editor_replace(selected, 0..3, "x"));
        assert!(u.t.focus(u.field));
        assert_ne!(u.t.editor_state().unwrap().epoch, epoch);
        assert!(
            !u.t.editor_replace(selected, 0..3, "x"),
            "refocus invalidates session"
        );
    }

    #[test]
    fn editor_marked_selection_checks_boundaries_and_commits_once() {
        let mut u = ui("ab");
        let s = u.t.editor_state().unwrap();
        let guard = crate::EditorGuard {
            owner: u.field,
            epoch: s.epoch,
            generation: s.generation,
            text: "ab",
            selection: (s.cursor, s.anchor),
            preedit: "",
            preedit_selection: (0, 0),
        };
        assert!(
            !u.t.editor_preedit(guard, "日本", (1, 0)),
            "inside a codepoint"
        );
        assert_eq!(u.t.preedit(), "");
        assert!(u.t.editor_preedit(guard, "日本", (0, 3)));
        assert!(!u.t.editor_preedit(guard, "x", (1, 1)), "stale composition");
        let marked = crate::EditorGuard {
            generation: u.t.editor_state().unwrap().generation,
            preedit: "日本",
            preedit_selection: (0, 3),
            ..guard
        };
        assert!(!u.t.editor_select(marked, (0, 0)));
        assert!(
            !u.t.editor_preedit(
                crate::EditorGuard {
                    preedit_selection: (6, 6),
                    ..marked
                },
                "x",
                (1, 1)
            ),
            "stale marked selection"
        );
        assert!(u.t.editor_replace(marked, 2..2, "日本"));
        assert_eq!(u.t.editor_state().unwrap().text, "ab日本");
        assert_eq!(u.t.preedit(), "");
        assert!(
            !u.t.editor_replace(marked, 2..2, "日本"),
            "duplicate commit"
        );
    }

    #[test]
    fn editor_generation_rejects_restored_text_selection_and_composition() {
        let mut u = ui("ab");
        let original = u.t.editor_state().unwrap();
        let old = crate::EditorGuard {
            owner: u.field,
            epoch: original.epoch,
            generation: original.generation,
            text: "ab",
            selection: (2, 2),
            preedit: "",
            preedit_selection: (0, 0),
        };
        // set_text is also the reconciliation path for a declarative text field.
        u.t.set_text(u.field, "xy");
        u.t.set_text(u.field, "ab");
        assert_eq!(u.t.editor_state().unwrap().text, old.text);
        assert!(!u.t.editor_replace(old, 0..2, "bad"));

        let state = u.t.editor_state().unwrap();
        let after_text = crate::EditorGuard {
            generation: state.generation,
            ..old
        };
        u.t.set_input_cursor(u.field, 0);
        u.t.set_input_cursor(u.field, 2);
        assert!(!u.t.editor_select(after_text, (0, 0)));

        let state = u.t.editor_state().unwrap();
        let after_selection = crate::EditorGuard {
            generation: state.generation,
            ..old
        };
        u.t.set_preedit("x");
        u.t.set_preedit("");
        assert!(!u.t.editor_preedit(after_selection, "new", (3, 3)));
    }

    #[test]
    fn editor_generation_exhaustion_fails_closed() {
        let mut u = ui("a");
        u.t.editor_generation = Some(u64::MAX);
        let s = u.t.editor_state().unwrap();
        let guard = crate::EditorGuard {
            owner: u.field,
            epoch: s.epoch,
            generation: s.generation,
            text: "a",
            selection: (1, 1),
            preedit: "",
            preedit_selection: (0, 0),
        };
        u.t.set_input_cursor(u.field, 0);
        assert!(u.t.editor_state().is_none());
        assert!(!u.t.editor_select(guard, (0, 0)));
        u.t.set_input_cursor(u.field, 1);
        assert!(u.t.editor_state().is_none(), "generation must never wrap");
        u.t.clear();
        assert_eq!(u.t.editor_generation, None, "clear must not revive it");
    }

    #[test]
    fn regression_grapheme_navigation_deletion_and_selection() {
        for cluster in ["a\u{301}", "👩\u{200d}💻", "🇷🇴"] {
            let mut u = ui(cluster);
            u.t.edit(Edit::Left(false));
            assert_eq!(state(&u).1, 0, "left: {cluster:?}");
            u.t.type_text("X");
            assert_eq!(state(&u).0, format!("X{cluster}"));
            u.t.edit(Edit::Undo);
            u.t.edit(Edit::End(false));
            u.t.edit(Edit::Left(true));
            assert_eq!(u.t.selected_text(), Some(cluster));
            u.t.edit(Edit::Backspace);
            assert_eq!(state(&u).0, "");
            u.t.edit(Edit::Undo);
            u.t.edit(Edit::Home(false));
            u.t.edit(Edit::Delete);
            assert_eq!(state(&u).0, "");
        }
    }

    #[cfg(feature = "q5-shaped-caret-test")]
    #[test]
    fn regression_grapheme_caret_in_bitmap_and_parley_modes() {
        let text = "a\u{301}";
        assert_eq!(
            fusuma_fonts::FontSet::default_set().sans.unwrap().id,
            "inter"
        );
        let mut theme = THEME;
        theme.fonts.body = fusuma_render::Font::Sans;
        let style = theme.text_style(TextRole::Body);
        for runtime in [false, true] {
            let mut r = screen();
            r.set_run_time_text(runtime);
            if runtime {
                assert!(
                    r.measure_text_ink(text, Point::new(0, 0), &style).is_some(),
                    "runtime vector text is required"
                );
            }
            let mut u = ui(text);
            u.t.update(&r, &theme, Rect::new(0, 0, 300, 120));
            u.t.edit(Edit::Left(false));
            u.t.update(&r, &theme, Rect::new(0, 0, 300, 120));
            assert_eq!(state(&u).1, 0, "runtime={runtime}");
            let caret = u.t.text_cursor().unwrap().x;
            u.t.edit(Edit::Home(false));
            u.t.update(&r, &theme, Rect::new(0, 0, 300, 120));
            assert_eq!(u.t.text_cursor().unwrap().x, caret, "runtime={runtime}");
            u.t.type_text("X");
            assert_eq!(state(&u).0, "Xa\u{301}", "runtime={runtime}");
        }
    }

    #[test]
    fn regression_grapheme_cursor_clamps_and_edit_resegments() {
        let mut u = ui("a\u{301}b");
        u.t.set_input_cursor(u.field, 2);
        assert_eq!(state(&u).1, 0);
        u.t.set_input_cursor(u.field, 3);
        u.t.type_text("\u{200d}");
        assert_eq!(state(&u).1, 6);
        u.t.edit(Edit::Home(false));
        u.t.edit(Edit::WordRight(true));
        let (text, c, a) = state(&u);
        assert_eq!(floor_boundary(&text, c), c);
        assert_eq!(floor_boundary(&text, a), a);

        // Inserting a base before an existing combining mark merges across the insertion.
        let mut u = ui("\u{301}");
        u.t.set_input_cursor(u.field, 0);
        u.t.type_text("a");
        assert_eq!(state(&u), ("a\u{301}".into(), 3, 3));

        // Deleting the separator merges regional indicators into one grapheme.
        let mut u = ui("🇷x🇴");
        u.t.set_input_cursor(u.field, "🇷".len());
        u.t.edit(Edit::Delete);
        assert_eq!(state(&u), ("🇷🇴".into(), 0, 0));
    }

    #[test]
    fn regression_grapheme_vertical_column() {
        let s = "a\u{301}b\n👩\u{200d}💻z";
        let second = s.find('\n').unwrap() + 1;
        assert_eq!(line_and_column(s, "a\u{301}".len()), (0, 1));
        assert_eq!(byte_at_column(s, second, 1), second + "👩\u{200d}💻".len());
    }

    #[test]
    fn input_measure_caret_and_pointer_use_the_theme_body_style() {
        use core::cell::RefCell;
        struct Recording {
            inner: Rgba,
            seen: RefCell<Vec<(&'static str, TextStyle)>>,
        }
        impl fusuma_render::Measure for Recording {
            fn measure_text(&self, text: &str, style: &TextStyle) -> fusuma_render::Size {
                self.seen.borrow_mut().push(("measure", *style));
                Renderer::measure_text(&self.inner, text, style)
            }
            fn caret_x(&self, text: &str, style: &TextStyle, at: usize) -> u32 {
                self.seen.borrow_mut().push(("caret", *style));
                Renderer::caret_x(&self.inner, text, style, at)
            }
            fn index_at(&self, text: &str, style: &TextStyle, x: i32) -> usize {
                self.seen.borrow_mut().push(("index", *style));
                Renderer::index_at(&self.inner, text, style, x)
            }
        }
        let mut u = ui("test");
        let mut theme = THEME;
        theme.fonts.body = fusuma_render::Font::SansMedium;
        let r = Recording {
            inner: screen(),
            seen: RefCell::new(Vec::new()),
        };
        let i = u.t.slot(u.field).unwrap();
        let _ = u.t.area_geometry(i, &r, &theme);
        let _ = u.t.input_metrics(i, &r, &theme);
        let rect = u.t.rect(u.field).unwrap();
        u.t.pointer(Pointer::Down(Point::new(rect.x + 10, rect.y + 5)));
        u.t.resolve_input(&r, &theme);
        let seen = r.seen.borrow();
        for name in ["measure", "caret", "index"] {
            assert!(seen.iter().any(|(op, _)| *op == name), "missing {name}");
        }
        for (name, style) in seen.iter() {
            assert_eq!(*style, theme.text_style(TextRole::Body), "{name}");
        }
    }

    /// A renderer that reports a UTF-8 scalar boundary inside a grapheme.
    struct SplitGrapheme(Rgba);

    impl fusuma_render::Measure for SplitGrapheme {
        fn measure_text(&self, text: &str, style: &TextStyle) -> fusuma_render::Size {
            Renderer::measure_text(&self.0, text, style)
        }
        fn index_at(&self, _text: &str, _style: &TextStyle, _x: i32) -> usize {
            1
        }
    }

    #[test]
    fn regression_grapheme_pointer_does_not_trust_scalar_renderer_boundary() {
        let mut u = ui("a\u{301}b");
        let r = SplitGrapheme(screen());
        u.t.update(&r, &THEME, Rect::new(0, 0, 300, 120));
        let rect = u.t.rect(u.field).unwrap();
        u.t.pointer(Pointer::Down(Point::new(rect.x + 10, rect.y + 5)));
        u.t.update(&r, &THEME, Rect::new(0, 0, 300, 120));
        assert_eq!(state(&u).1, 0);
    }

    #[test]
    fn typing_inserts_at_the_cursor_and_reports_a_change() {
        let mut u = ui("");
        u.t.type_text("héllo");
        assert_eq!(
            state(&u),
            ("héllo".into(), 6, 6),
            "the cursor is in bytes, é is two"
        );
        assert_eq!(u.t.pop_action().unwrap().kind, ActionKind::TextChanged);
        u.t.edit(Edit::Left(false));
        u.t.edit(Edit::Left(false));
        u.t.type_text("X");
        assert_eq!(state(&u).0, "hélXlo");
    }

    #[test]
    fn the_cursor_moves_by_characters_and_stops_at_the_ends() {
        let mut u = ui("aé");
        assert_eq!(state(&u).1, 3, "built with the cursor at the end");
        u.t.edit(Edit::Left(false));
        assert_eq!(state(&u).1, 1, "left of é is a character boundary");
        u.t.edit(Edit::Left(false));
        u.t.edit(Edit::Left(false));
        assert_eq!(state(&u).1, 0);
        u.t.edit(Edit::Right(false));
        u.t.edit(Edit::Right(false));
        u.t.edit(Edit::Right(false));
        assert_eq!(state(&u).1, 3);
        u.t.edit(Edit::Home(false));
        assert_eq!(state(&u).1, 0);
        u.t.edit(Edit::End(false));
        assert_eq!(state(&u).1, 3);
    }

    #[test]
    fn backspace_and_delete_remove_whole_characters() {
        let mut u = ui("aéb");
        u.t.edit(Edit::Left(false));
        u.t.edit(Edit::Backspace);
        assert_eq!(state(&u), ("ab".into(), 1, 1));
        u.t.edit(Edit::Delete);
        assert_eq!(state(&u), ("a".into(), 1, 1));
        u.t.edit(Edit::Delete);
        assert_eq!(state(&u).0, "a", "nothing after the cursor");
        u.t.edit(Edit::Backspace);
        u.t.edit(Edit::Backspace);
        assert_eq!(state(&u), (String::new(), 0, 0));
        let _ = (u.t.pop_action(), u.t.pop_action(), u.t.pop_action());
        u.t.edit(Edit::Backspace);
        assert_eq!(u.t.pop_action(), None, "no change, no action");
    }

    #[test]
    fn a_selection_is_replaced_by_typing_and_removed_by_backspace() {
        let mut u = ui("hello world");
        u.t.edit(Edit::Home(false));
        for _ in 0..5 {
            u.t.edit(Edit::Right(true));
        }
        assert_eq!(u.t.selected_text(), Some("hello"));
        u.t.type_text("bye");
        assert_eq!(state(&u), ("bye world".into(), 3, 3));
        assert_eq!(u.t.selected_text(), None);
        u.t.edit(Edit::SelectAll);
        assert_eq!(u.t.selected_text(), Some("bye world"));
        u.t.edit(Edit::Backspace);
        assert_eq!(state(&u), (String::new(), 0, 0));
    }

    #[test]
    fn an_arrow_collapses_a_selection_to_its_edge_without_moving_further() {
        let mut u = ui("abcdef");
        u.t.edit(Edit::Home(false));
        u.t.edit(Edit::Right(true));
        u.t.edit(Edit::Right(true));
        u.t.edit(Edit::Right(true));
        assert_eq!(state(&u), ("abcdef".into(), 3, 0));
        u.t.edit(Edit::Right(false));
        assert_eq!(state(&u).1, 3, "to the right edge of the selection");
        u.t.edit(Edit::Left(true));
        u.t.edit(Edit::Left(false));
        assert_eq!(state(&u).1, 2, "to the left edge");
        u.t.edit(Edit::End(true));
        assert_eq!(u.t.selected_text(), Some("cdef"));
    }

    #[test]
    fn control_characters_are_refused_and_the_capacity_is_kept_at_a_character_boundary() {
        let mut u = ui("");
        u.t.type_text("a\nb\tc\r\u{7f}");
        assert_eq!(state(&u).0, "abc");
        let mut u = ui("");
        u.t.type_text(&"é".repeat(INPUT_CAP));
        let (s, c, _) = state(&u);
        assert_eq!(s.len(), INPUT_CAP);
        assert!(s.chars().all(|ch| ch == 'é') && c == INPUT_CAP);
        u.t.type_text("x");
        assert_eq!(state(&u).0.len(), INPUT_CAP, "full is full");
    }

    #[test]
    fn code_sets_the_text_without_an_action_and_the_cursor_goes_to_the_end() {
        let mut u = ui("abc");
        u.t.set_text(u.field, "hello");
        assert_eq!(state(&u), ("hello".into(), 5, 5));
        assert_eq!(u.t.pop_action(), None);
        u.t.set_input_cursor(u.field, 99);
        assert_eq!(state(&u).1, 5);
        let mut u2 = ui("é");
        u2.t.set_input_cursor(u2.field, 1);
        assert_eq!(
            state(&u2).1,
            0,
            "a position inside a character moves back to its start"
        );
    }

    #[test]
    fn space_types_in_a_field_and_presses_anything_else() {
        let mut u = ui("a");
        u.t.type_text(" ");
        assert_eq!(state(&u).0, "a ");
        assert_eq!(u.t.pop_action().unwrap().kind, ActionKind::TextChanged);
        assert!(u.t.focus(u.other));
        u.t.type_text(" ");
        assert_eq!(
            u.t.pop_action().map(|a| a.source),
            Some(u.other),
            "the button was pressed"
        );
        u.t.type_text("zzz");
        assert_eq!(
            state(&u).0,
            "a ",
            "typing with the focus elsewhere changes nothing"
        );
        u.t.edit(Edit::Backspace);
        assert_eq!(state(&u).0, "a ");
    }

    #[test]
    fn the_input_method_composes_then_commits_and_a_focus_change_drops_the_composition() {
        let mut u = ui("ab");
        u.t.set_preedit("に");
        assert_eq!(u.t.preedit(), "に");
        assert_eq!(state(&u).0, "ab", "a composition is not text yet");
        u.t.type_text("日本");
        assert_eq!(u.t.preedit(), "", "committing ends it");
        assert_eq!(state(&u).0, "ab日本");
        u.t.set_preedit("x");
        assert!(u.t.focus(u.other));
        u.t.set_preedit("y");
        assert_eq!(u.t.preedit(), "", "no field, no composition");
        assert!(!u.t.wants_text());
        assert!(u.t.focus(u.field));
        assert!(u.t.wants_text());
    }

    #[test]
    fn the_copy_text_is_the_selection_and_nothing_when_another_widget_has_the_focus() {
        let mut u = ui("secret");
        assert_eq!(u.t.selected_text(), None);
        u.t.edit(Edit::SelectAll);
        assert_eq!(u.t.selected_text(), Some("secret"));
        assert!(u.t.focus(u.other));
        assert_eq!(u.t.selected_text(), None);
    }

    #[test]
    fn a_press_puts_the_cursor_between_the_characters_nearest_to_it() {
        let mut u = ui("abcdef");
        let r = u.t.rect(u.field).unwrap();
        let inner_x = r.x + THEME.spacing.sm as i32;
        let w = |n: usize| {
            screen()
                .measure_text(&"abcdef"[..n], &THEME.text_style(TextRole::Body))
                .w as i32
        };
        let y = r.y + (r.h / 2) as i32;
        // Just right of the third character's left edge: nearest boundary is 3, and just left of it too.
        for (x, want) in [
            (inner_x + w(3) + 2, 3),
            (inner_x + w(3) - 2, 3),
            (inner_x + w(1) + 1, 1),
            (r.x + 3, 0),
            (r.right() - 2, 6),
        ] {
            // Time passes between presses: two quick ones near each other are a double click.
            u.t.advance(&THEME, 1000);
            u.t.pointer(Pointer::Down(Point::new(x, y)));
            u.t.pointer(Pointer::Up(Point::new(x, y)));
            relayout(&mut u);
            assert_eq!(state(&u).1, want, "press at x = {x}");
        }
    }

    /// A renderer that reads right to left: the caret of byte `at` is that many characters in from the right.
    struct Mirror(Rgba);

    impl fusuma_render::Measure for Mirror {
        fn measure_text(&self, text: &str, style: &TextStyle) -> fusuma_render::Size {
            fusuma_render::Renderer::measure_text(&self.0, text, style)
        }

        fn caret_x(&self, text: &str, style: &TextStyle, at: usize) -> u32 {
            let w = |s: &str| fusuma_render::Renderer::measure_text(&self.0, s, style).w;
            w(text) - w(&text[..at.min(text.len())])
        }

        fn index_at(&self, text: &str, style: &TextStyle, x: i32) -> usize {
            (0..=text.len())
                .filter(|&i| text.is_char_boundary(i))
                .min_by_key(|&i| (i64::from(self.caret_x(text, style, i)) - i64::from(x)).abs())
                .unwrap_or(0)
        }
    }

    #[test]
    fn virtual_geometry_refuses_visual_bidi_join_ambiguity() {
        let mut u = ui("aXb");
        u.t.set_input_cursor(u.field, 2);
        u.t.edit(Edit::Left(true));
        let epoch = u.t.editor_state().unwrap().epoch;
        let before = crate::EditorGuard {
            owner: u.field,
            epoch,
            generation: u.t.editor_state().unwrap().generation,
            text: "aXb",
            selection: (1, 2),
            preedit: "",
            preedit_selection: (0, 0),
        };
        assert!(u.t.editor_preedit(before, "abc", (1, 1)));
        let marked = crate::EditorGuard {
            owner: u.field,
            epoch,
            generation: u.t.editor_state().unwrap().generation,
            text: "aXb",
            selection: (1, 2),
            preedit: "abc",
            preedit_selection: (1, 1),
        };
        let r = Mirror(screen());
        u.t.update(&r, &THEME, Rect::new(0, 0, 300, 120));
        assert_eq!(u.t.editor_caret(&r, &THEME, marked, 2), u.t.text_cursor());
        assert!(
            u.t.editor_caret(&r, &THEME, marked, 1).is_none(),
            "prefix and reversed marked text disagree on the join caret"
        );
    }

    #[test]
    fn marked_selection_caret_and_rectangles_use_shaped_run_and_refuse_stale_updates() {
        let mut u = ui("aXb");
        u.t.set_input_cursor(u.field, 2);
        u.t.edit(Edit::Left(true));
        let epoch = u.t.editor_state().unwrap().epoch;
        let guard = crate::EditorGuard {
            owner: u.field,
            epoch,
            generation: u.t.editor_state().unwrap().generation,
            text: "aXb",
            selection: (1, 2),
            preedit: "",
            preedit_selection: (0, 0),
        };
        assert!(
            !u.t.editor_preedit(guard, "a\u{301}b", (1, 0)),
            "inside a grapheme"
        );
        assert!(u.t.editor_preedit(guard, "abc", (1, 2)));
        assert!(u.t.editor_state().unwrap().preedit_rects.is_none());
        let r = screen();
        u.t.update(&r, &THEME, Rect::new(0, 0, 300, 120));
        let style = THEME.text_style(TextRole::Body);
        let i = u.t.slot(u.field).unwrap();
        let (shift, _) = u.t.input_metrics(i, &r, &THEME);
        let origin = u.t.input_inner(i, &THEME).x - shift as i32
            + Renderer::measure_text(&r, "a", &style).w as i32;
        let caret = fusuma_render::Measure::caret_x(&r, "abc", &style, 1);
        assert_eq!(u.t.text_cursor().unwrap().x, origin + caret as i32);
        let mut expected = Vec::new();
        fusuma_render::Measure::selection_spans(&r, "abc", &style, 1, 2, &mut |a, b| {
            expected.push((origin + a, (b - a) as u32))
        });
        assert!(!expected.is_empty());
        let state = u.t.editor_state().unwrap();
        assert_eq!(state.preedit_selection, (1, 2));
        let actual: Vec<_> = state
            .preedit_rects
            .unwrap()
            .iter()
            .map(|r| (r.x, r.w))
            .collect();
        assert_eq!(actual, expected);
        assert!(!u.t.editor_preedit(guard, "x", (1, 1)), "stale text");
        let marked = crate::EditorGuard {
            generation: u.t.editor_state().unwrap().generation,
            preedit: "abc",
            preedit_selection: (1, 2),
            ..guard
        };
        assert!(u.t.editor_preedit(marked, "abc", (2, 1)));
        assert!(
            !u.t.editor_preedit(marked, "abc", (2, 2)),
            "stale selection"
        );
        assert!(u.t.editor_state().unwrap().preedit_rects.is_none());
    }

    #[test]
    fn marked_selection_geometry_refuses_span_overflow() {
        struct Many(Rgba);
        impl fusuma_render::Measure for Many {
            fn measure_text(&self, text: &str, style: &TextStyle) -> fusuma_render::Size {
                Renderer::measure_text(&self.0, text, style)
            }
            fn selection_spans(
                &self,
                _: &str,
                _: &TextStyle,
                _: usize,
                _: usize,
                out: &mut dyn FnMut(i32, i32),
            ) {
                for x in 0..5 {
                    out(x * 2, x * 2 + 1);
                }
            }
        }
        let mut u = ui("ab");
        let s = u.t.editor_state().unwrap();
        let guard = crate::EditorGuard {
            owner: u.field,
            epoch: s.epoch,
            generation: s.generation,
            text: "ab",
            selection: (s.cursor, s.anchor),
            preedit: "",
            preedit_selection: (0, 0),
        };
        assert!(u.t.editor_preedit(guard, "ab", (0, 2)));
        u.t.update(&Many(screen()), &THEME, Rect::new(0, 0, 300, 120));
        assert!(u.t.editor_state().unwrap().preedit_rects.is_none());
    }

    #[test]
    fn regression_preedit_selection_spans_follow_painted_runs() {
        let r = screen();
        let style = THEME.text_style(TextRole::Body);
        let text = "ab\u{301}cd";
        let cur = "ab\u{301}".len();
        let width = |s: &str| Renderer::measure_text(&r, s, &style).w as i32;
        let mut spans = Vec::new();
        let mut collect = |pre: &str, range| {
            spans.clear();
            composition_selection_spans(&r, text, &style, pre, cur, range, &mut |a, b| {
                spans.push((a, b));
            });
            spans.clone()
        };
        let start = width("a");
        let prefix = width(&text[..cur]);
        let offset = prefix + width("ZZ");
        assert_eq!(collect("ZZ", 1..cur), [(start, prefix)]);
        assert_eq!(collect("ZZ", cur..cur + 1), [(offset, offset + width("c"))]);
        assert_eq!(
            collect("ZZ", 1..cur + 1),
            [(start, prefix), (offset, offset + width("c"))]
        );
        assert_eq!(collect("", 1..cur + 1), [(start, width(&text[..cur + 1]))]);
    }

    #[cfg(feature = "q5-shaped-caret-test")]
    #[test]
    fn regression_preedit_selection_spans_preserve_parley_bidi_geometry() {
        let mut r = screen();
        let mut theme = THEME;
        theme.fonts.body = fusuma_render::Font::Sans;
        let style = theme.text_style(TextRole::Body);
        let text = "abc אבג";
        let cursor = "abc ".len();
        let preedit = "XY";
        assert!(r.measure_text_ink(text, Point::new(0, 0), &style).is_some());
        let offset = (Renderer::measure_text(&r, &text[..cursor], &style).w
            + Renderer::measure_text(&r, preedit, &style).w) as i32;
        let mut expected = Vec::new();
        Renderer::selection_spans(
            &r,
            &text[cursor..],
            &style,
            0,
            text.len() - cursor,
            &mut |a, b| {
                expected.push((a + offset, b + offset));
            },
        );
        assert!(!expected.is_empty());
        let mut got = Vec::new();
        composition_selection_spans(
            &r,
            text,
            &style,
            preedit,
            cursor,
            cursor..text.len(),
            &mut |a, b| {
                got.push((a, b));
            },
        );
        assert_eq!(got, expected);
    }

    #[test]
    fn regression_preedit_virtually_replaces_selected_committed_range() {
        let mut selected = ui("abXcd");
        selected.t.set_input_cursor(selected.field, 3);
        selected.t.edit(Edit::Left(true));
        assert_eq!(selected.t.selected_text(), Some("X"));
        selected.t.set_preedit("ZZ");
        let mut reference = ui("abcd");
        reference.t.set_input_cursor(reference.field, 2);
        reference.t.set_preedit("ZZ");
        let mut a = screen();
        let mut b = screen();
        for (u, r) in [(&mut selected, &mut a), (&mut reference, &mut b)] {
            u.t.update(r, &THEME, Rect::new(0, 0, 300, 120));
            r.clear(THEME.colors.background).unwrap();
            u.t.paint(r, &THEME).unwrap();
        }
        assert_eq!(selected.t.text_cursor(), reference.t.text_cursor());
        for y in 0..120 {
            for x in 0..300 {
                assert_eq!(a.pixel(x, y), b.pixel(x, y), "at {x},{y}");
            }
        }
    }

    #[test]
    fn regression_bidi_preedit_caret_follows_the_painted_runs() {
        let text = "ab\u{301}cd";
        let mut u = ui(text);
        let r = Mirror(screen());
        let style = THEME.text_style(TextRole::Body);
        let i = u.t.slot(u.field).unwrap();
        let at = text.len();
        let prefix = fusuma_render::Measure::measure_text(&r, text, &style).w;
        assert_ne!(
            fusuma_render::Measure::caret_x(&r, text, &style, at),
            prefix,
            "fixture must reverse the text"
        );
        u.t.set_preedit("xy");
        let in_preedit = fusuma_render::Measure::caret_x(&r, "xy", &style, 2);
        assert_ne!(
            in_preedit,
            fusuma_render::Measure::measure_text(&r, "xy", &style).w
        );
        u.t.update(&r, &THEME, Rect::new(0, 0, 300, 120));
        let (shift, caret) = u.t.input_metrics(i, &r, &THEME);
        assert_eq!(caret, prefix + in_preedit);
        let inner = u.t.input_inner(i, &THEME);
        assert_eq!(
            u.t.text_cursor().unwrap().x,
            inner.x + caret as i32 - shift as i32
        );
        assert_eq!(
            state(&u).1,
            at,
            "preedit must not move the underlying grapheme cursor"
        );
        u.t.set_preedit("");
        u.t.update(&r, &THEME, Rect::new(0, 0, 300, 120));
        assert_eq!(
            u.t.input_metrics(i, &r, &THEME).1,
            fusuma_render::Measure::caret_x(&r, text, &style, at)
        );
    }

    #[cfg(feature = "q5-shaped-caret-test")]
    #[test]
    fn marked_internal_caret_and_selection_use_parley_bidi_geometry() {
        let mut u = ui("abXcd");
        u.t.set_input_cursor(u.field, 3);
        u.t.edit(Edit::Left(true));
        let guard = crate::EditorGuard {
            owner: u.field,
            epoch: u.t.editor_state().unwrap().epoch,
            generation: u.t.editor_state().unwrap().generation,
            text: "abXcd",
            selection: (2, 3),
            preedit: "",
            preedit_selection: (0, 0),
        };
        let marked = "אבג";
        assert!(u.t.editor_preedit(guard, marked, (2, 4)));
        let mut theme = THEME;
        theme.fonts.body = fusuma_render::Font::Sans;
        let style = theme.text_style(TextRole::Body);
        let mut r = screen();
        assert!(
            r.measure_text_ink(marked, Point::new(0, 0), &style)
                .is_some()
        );
        u.t.update(&r, &theme, Rect::new(0, 0, 300, 120));
        let i = u.t.slot(u.field).unwrap();
        let (shift, _) = u.t.input_metrics(i, &r, &theme);
        let origin = u.t.input_inner(i, &theme).x - shift as i32
            + Renderer::measure_text(&r, "ab", &style).w as i32;
        assert_eq!(
            u.t.text_cursor().unwrap().x,
            origin + Renderer::caret_x(&r, marked, &style, 2) as i32
        );
        let mut expected = Vec::new();
        Renderer::selection_spans(&r, marked, &style, 2, 4, &mut |l, rt| {
            expected.push((origin + l, (rt - l) as u32))
        });
        assert!(!expected.is_empty());
        let actual: Vec<_> =
            u.t.editor_state()
                .unwrap()
                .preedit_rects
                .unwrap()
                .iter()
                .map(|r| (r.x, r.w))
                .collect();
        assert_eq!(actual, expected);
    }

    #[cfg(feature = "q5-shaped-caret-test")]
    #[test]
    fn regression_bidi_preedit_caret_with_parley() {
        let text = "abc אבג";
        let preedit = "אבג";
        let mut theme = THEME;
        theme.fonts.body = fusuma_render::Font::Sans;
        let style = theme.text_style(TextRole::Body);
        let mut r = screen();
        assert!(
            r.measure_text_ink(text, Point::new(0, 0), &style).is_some(),
            "runtime vector text is required"
        );
        let prefix = Renderer::measure_text(&r, text, &style).w;
        let before = Renderer::caret_x(&r, text, &style, text.len());
        let preedit_width = Renderer::measure_text(&r, preedit, &style).w;
        let preedit_end = Renderer::caret_x(&r, preedit, &style, preedit.len());
        assert_ne!(before, prefix, "fixture must exercise the bidi caret");
        assert_ne!(
            preedit_end, preedit_width,
            "fixture must exercise RTL preedit"
        );
        let mut u = ui(text);
        u.t.set_preedit(preedit);
        u.t.update(&r, &theme, Rect::new(0, 0, 300, 120));
        let i = u.t.slot(u.field).unwrap();
        let (shift, caret) = u.t.input_metrics(i, &r, &theme);
        assert_eq!(caret, prefix + preedit_end);
        assert_eq!(
            u.t.text_cursor().unwrap().x,
            u.t.input_inner(i, &theme).x + caret as i32 - shift as i32
        );
        assert_eq!(state(&u).1, text.len());
    }

    #[test]
    fn the_caret_and_a_press_follow_what_the_renderer_says_of_the_text_not_the_width_of_a_prefix() {
        let mut u = ui("abcdef");
        let m = Mirror(screen());
        u.t.update(&m, &THEME, Rect::new(0, 0, 300, 120));
        let end = u.t.text_cursor().unwrap();
        u.t.edit(Edit::Home(false));
        u.t.update(&m, &THEME, Rect::new(0, 0, 300, 120));
        let start = u.t.text_cursor().unwrap();
        assert!(
            start.x > end.x + 20,
            "the start is at the right: {start:?} {end:?}"
        );
        // A press at the right edge of the text lands at byte 0, at the left of it at the end.
        let r = u.t.rect(u.field).unwrap();
        let y = r.y + (r.h / 2) as i32;
        for (x, want) in [(start.x + 1, 0), (end.x, 6)] {
            u.t.advance(&THEME, 1000);
            u.t.pointer(Pointer::Down(Point::new(x, y)));
            u.t.pointer(Pointer::Up(Point::new(x, y)));
            u.t.update(&m, &THEME, Rect::new(0, 0, 300, 120));
            assert_eq!(state(&u).1, want, "press at x = {x}");
        }
    }

    #[test]
    fn a_press_focuses_the_field_and_tab_reaches_it() {
        let mut u = ui("x");
        assert!(u.t.focus(u.other));
        let r = u.t.rect(u.field).unwrap();
        let p = Point::new(r.x + 10, r.y + 5);
        u.t.pointer(Pointer::Down(p));
        u.t.pointer(Pointer::Up(p));
        assert!(u.t.is_focused(u.field));
        assert!(u.t.pop_action().is_none(), "focusing sends nothing");
        u.t.key(crate::Key::Next);
        assert!(u.t.is_focused(u.other));
        u.t.key(crate::Key::Prev);
        assert!(u.t.is_focused(u.field));
    }

    #[test]
    fn the_caret_rectangle_follows_the_cursor_and_is_absent_without_the_focus() {
        let mut u = ui("abc");
        relayout(&mut u);
        let end = u.t.text_cursor().unwrap();
        u.t.edit(Edit::Home(false));
        relayout(&mut u);
        let start = u.t.text_cursor().unwrap();
        assert!(end.x > start.x && end.y == start.y && start.w == 2 && start.h > 0);
        let r = u.t.rect(u.field).unwrap();
        assert!(
            start.x >= r.x && start.bottom() <= r.bottom(),
            "inside the field"
        );
        assert!(u.t.focus(u.other));
        relayout(&mut u);
        assert_eq!(u.t.text_cursor(), None);
    }

    #[test]
    fn a_long_text_scrolls_to_keep_the_caret_in_view_and_never_draws_outside_the_field() {
        let mut u = ui("");
        u.t.type_text(&"w".repeat(60));
        relayout(&mut u);
        let r = u.t.rect(u.field).unwrap();
        let caret = u.t.text_cursor().unwrap();
        assert!(
            caret.right() <= r.right() && caret.x >= r.x,
            "{caret:?} within {r:?}"
        );
        let mut s = screen();
        s.clear(THEME.colors.background).unwrap();
        u.t.paint(&mut s, &THEME).unwrap();
        // Right of the field (the screen is wider than the padded column) nothing is drawn.
        for x in (r.right() + 2)..300 {
            for y in r.y..r.bottom() {
                assert_eq!(s.pixel(x, y), Some(THEME.colors.background), "({x}, {y})");
            }
        }
    }

    #[test]
    fn the_field_draws_a_border_a_caret_and_a_selection() {
        let mut u = ui("abc");
        let mut s = screen();
        let r = u.t.rect(u.field).unwrap();
        s.clear(THEME.colors.background).unwrap();
        relayout(&mut u);
        u.t.paint(&mut s, &THEME).unwrap();
        let caret = u.t.text_cursor().unwrap();
        assert_eq!(
            s.pixel(caret.x, caret.y + 4),
            Some(THEME.colors.primary),
            "the caret"
        );
        assert_eq!(
            s.pixel(r.x + (r.w / 2) as i32, r.y),
            Some(THEME.colors.primary),
            "a focused border"
        );
        u.t.edit(Edit::SelectAll);
        relayout(&mut u);
        s.clear(THEME.colors.background).unwrap();
        u.t.paint(&mut s, &THEME).unwrap();
        let inner_x = r.x + THEME.spacing.sm as i32;
        assert_eq!(
            s.pixel(inner_x + 1, r.y + (r.h / 2) as i32 - 6),
            Some(THEME.colors.primary),
            "the selection"
        );
        assert!(u.t.focus(u.other));
        relayout(&mut u);
        s.clear(THEME.colors.background).unwrap();
        u.t.paint(&mut s, &THEME).unwrap();
        assert_ne!(
            s.pixel(r.x + (r.w / 2) as i32, r.y),
            Some(THEME.colors.primary),
            "an unfocused border"
        );
    }

    #[test]
    fn regression_fusuma_field_has_a_quiet_rest_edge_and_visible_focus() {
        let mut u = ui("abc");
        let mut s = screen();
        for colors in [crate::Palette::WASHI.dark, crate::Palette::WASHI.light] {
            let theme = Theme::FUSUMA.with_colors(colors);
            for (focus, expected) in [(u.other, colors.border), (u.field, colors.primary)] {
                assert!(u.t.focus(focus));
                u.t.update(&s, &theme, Rect::new(0, 0, 300, 120));
                let rect = u.t.rect(u.field).unwrap();
                s.clear(colors.background).unwrap();
                u.t.paint(&mut s, &theme).unwrap();
                assert_eq!(
                    s.pixel(rect.x + (rect.w / 2) as i32, rect.y),
                    Some(expected)
                );
            }
        }
    }

    #[test]
    fn regression_keyboard_focus_has_inset_indicator_on_fields_and_areas() {
        for (base, palette) in [
            (Theme::FUSUMA, crate::Palette::WASHI),
            (Theme::CYBERDECK, crate::Palette::CYBERDECK),
            (Theme::GLASS, crate::Palette::GLASS),
        ] {
            for colors in [palette.dark, palette.light] {
                let theme = base.with_colors(colors);
                for area in [false, true] {
                    let mut tree = Tree::<4>::new();
                    let root = tree.column(None, Style::new().padding(8)).unwrap();
                    let field = if area {
                        tree.text_area(Some(root), "", 2).unwrap()
                    } else {
                        tree.text_input(Some(root), "").unwrap()
                    };
                    let mut screen = screen();
                    tree.update(&screen, &theme, Rect::new(0, 0, 300, 120));
                    let rect = tree.rect(field).unwrap();
                    let inset = theme.border_width.saturating_mul(2).max(1);
                    let point = (rect.x + (rect.w / 2) as i32, rect.y + inset as i32);
                    let p = Point::new(rect.x + 5, rect.y + 5);
                    tree.pointer(Pointer::Down(p));
                    tree.pointer(Pointer::Up(p));
                    assert!(tree.is_focused(field));
                    tree.update(&screen, &theme, Rect::new(0, 0, 300, 120));
                    screen.clear(colors.background).unwrap();
                    tree.paint(&mut screen, &theme).unwrap();
                    let pointer_pixel = screen.pixel(point.0, point.1);
                    tree.key(crate::Key::Next);
                    assert!(tree.is_focused(field));
                    tree.update(&screen, &theme, Rect::new(0, 0, 300, 120));
                    screen.clear(colors.background).unwrap();
                    tree.paint(&mut screen, &theme).unwrap();
                    assert_eq!(screen.pixel(point.0, point.1), Some(colors.text));
                    assert_ne!(
                        pointer_pixel,
                        Some(colors.text),
                        "pointer focus must not acquire the keyboard indicator"
                    );
                    assert_eq!(tree.rect(field), Some(rect), "focus must not alter layout");
                }
            }
        }
    }

    #[test]
    fn a_disabled_field_takes_no_focus_no_text_and_no_edits() {
        let mut u = ui("abc");
        u.t.set_enabled(u.field, false);
        relayout(&mut u);
        assert!(!u.t.focus(u.field));
        u.t.type_text("zz");
        u.t.edit(Edit::Backspace);
        assert_eq!(state(&u).0, "abc");
        assert!(!u.t.wants_text());
    }

    #[test]
    fn text_calls_on_other_nodes_and_stale_handles_are_harmless() {
        let mut u = ui("a");
        assert_eq!(u.t.input_cursor(u.other), None);
        u.t.set_input_cursor(u.other, 3);
        let stale = u.other;
        u.t.remove(stale);
        assert_eq!(u.t.input_cursor(stale), None);
        let mut t = Tree::<2>::new();
        t.edit(Edit::SelectAll);
        t.type_text("x");
        t.set_preedit("y");
        assert_eq!(
            (t.selected_text(), t.text_cursor(), t.wants_text()),
            (None, None, false)
        );
    }

    #[test]
    fn an_explicit_width_and_the_default_are_both_honoured() {
        let mut t = Tree::<4>::new();
        let root = t.column(None, Style::new()).unwrap();
        let a = t.text_input(Some(root), "").unwrap();
        let b = t.text_input(Some(root), "").unwrap();
        t.set_style(b, Style::new().width(Length::Fixed(90)));
        t.update(&screen(), &THEME, Rect::new(0, 0, 300, 120));
        assert_eq!(t.rect(a).unwrap().w, THEME.control_height * 6);
        assert_eq!(t.rect(b).unwrap().w, 90);
        assert_eq!(t.rect(a).unwrap().h, THEME.control_height);
    }

    fn area(initial: &str, rows: u8) -> (Tree<8>, NodeId) {
        let mut t = Tree::<8>::new();
        let root = t
            .column(None, Style::new().padding(8).align(CrossAlign::Stretch))
            .unwrap();
        let a = t.text_area(Some(root), initial, rows).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 300, 200));
        t.focus(a);
        t.update(&screen(), &THEME, Rect::new(0, 0, 300, 200));
        (t, a)
    }

    #[test]
    fn enter_in_a_text_area_breaks_the_line_and_a_one_line_field_still_refuses_a_newline() {
        let (mut t, a) = area("", 3);
        t.type_text("ab");
        t.key(crate::Key::Activate);
        t.type_text("cd");
        assert_eq!(t.text(a), Some("ab\ncd"));
        // A pasted text with line breaks keeps them, and a carriage return is dropped.
        t.type_text("\r\nef");
        assert_eq!(t.text(a), Some("ab\ncd\nef"));
        // Enter replaces a selection, like typing.
        t.edit(Edit::SelectAll);
        t.key(crate::Key::Activate);
        assert_eq!(t.text(a), Some("\n"));
        // The change is reported once per edit.
        assert!(std::iter::from_fn(|| t.pop_action()).any(|x| x.kind == ActionKind::TextChanged));
        // A one-line field: Enter is a press (submit), and pasted breaks are dropped.
        let mut u = ui("");
        u.t.focus(u.field);
        u.t.type_text("a\nb");
        assert_eq!(u.t.text(u.field), Some("ab"));
        u.t.edit(Edit::Newline);
        assert_eq!(u.t.text(u.field), Some("ab"), "a field takes no line break");
    }

    #[test]
    fn up_and_down_move_between_lines_by_column_and_stop_at_the_ends_then_leave_for_the_next_widget()
     {
        let (mut t, a) = area("hello\nhi\nworld", 4);
        let at = |t: &Tree<8>| t.input_cursor(a).unwrap().0;
        // The cursor starts at the end: line 2, column 5.
        assert_eq!(at(&t), "hello\nhi\nworld".len());
        t.key(crate::Key::Up);
        assert_eq!(
            at(&t),
            "hello\nhi".len(),
            "line 1 is only two long: the end of it"
        );
        t.key(crate::Key::Up);
        assert_eq!(
            at(&t),
            2,
            "line 0 at column 2 (the column of the shorter line)"
        );
        t.set_input_cursor(a, 4);
        t.key(crate::Key::Down);
        assert_eq!(at(&t), "hello\nhi".len());
        t.key(crate::Key::Down);
        assert_eq!(at(&t), "hello\nhi\nwo".len());
        // Home and End go to the ends of the line, not of the text.
        t.edit(Edit::Home(false));
        assert_eq!(at(&t), "hello\nhi\n".len());
        t.edit(Edit::End(false));
        assert_eq!(at(&t), "hello\nhi\nworld".len());
        // On the last line Down leaves the field (the focus moves on); with nowhere to go it stays.
        t.key(crate::Key::Down);
        assert_eq!(at(&t), "hello\nhi\nworld".len());
        // Shift+Up extends the selection over the break.
        t.edit(Edit::Up(true));
        let (c, anchor) = t.input_cursor(a).unwrap();
        assert!(c < anchor, "{c} {anchor}");
        assert_eq!(t.selected_text().map(str::len), Some(anchor - c));
        // A move on a one-line field does nothing.
        let mut u = ui("abc");
        u.t.focus(u.field);
        u.t.edit(Edit::Up(false));
        assert_eq!(u.t.input_cursor(u.field), Some((3, 3)));
    }

    #[test]
    fn a_text_area_is_as_tall_as_its_rows_draws_each_line_on_its_own_row_and_puts_the_caret_on_the_cursors_line()
     {
        let (mut t, a) = area("one\ntwo\nthree", 3);
        let r = t.rect(a).unwrap();
        let single = {
            let (t1, f) = {
                let mut t = Tree::<8>::new();
                let root = t.column(None, Style::new().padding(8)).unwrap();
                let f = t.text_input(Some(root), "x").unwrap();
                t.update(&screen(), &THEME, Rect::new(0, 0, 300, 200));
                (t, f)
            };
            t1.rect(f).unwrap().h
        };
        let (mut two, two_id) = area("a\nb", 2);
        two.update(&screen(), &THEME, Rect::new(0, 0, 300, 200));
        assert!(
            r.h > two.rect(two_id).unwrap().h,
            "three rows are taller than two ({single} is a one-line field)"
        );
        // Draw it: ink on three separate bands.
        let mut s = screen();
        s.clear(THEME.colors.background).unwrap();
        t.paint(&mut s, &THEME).unwrap();
        let band = |y0: i32, y1: i32| {
            (r.x + 4..r.right() - 4)
                .flat_map(|x| (y0..y1).map(move |y| (x, y)))
                .filter(|&(x, y)| s.pixel(x, y) == Some(THEME.colors.text))
                .count()
        };
        let third = r.h as i32 / 3;
        let (b0, b1, b2) = (
            band(r.y, r.y + third),
            band(r.y + third, r.y + 2 * third),
            band(r.y + 2 * third, r.bottom() - 2),
        );
        assert!(
            b0 > 5 && b1 > 5 && b2 > 5,
            "ink in each line: {b0} {b1} {b2}"
        );
        // The caret is on the last line (the cursor is at the end), at the right of "three".
        let caret = t.text_cursor().unwrap();
        assert!(caret.y > r.y + 2 * third - 6, "{caret:?} in {r:?}");
        t.key(crate::Key::Up);
        t.update(&screen(), &THEME, Rect::new(0, 0, 300, 200));
        let up = t.text_cursor().unwrap();
        assert!(up.y < caret.y, "one line up: {up:?} {caret:?}");
        assert!(up.x < caret.x, "'two' is shorter than 'three'");
    }

    #[test]
    fn a_text_area_with_more_lines_than_rows_shows_the_ones_with_the_cursor_and_a_press_picks_the_line()
     {
        let text = "l0\nl1\nl2\nl3\nl4";
        let (mut t, a) = area(text, 2);
        let r = t.rect(a).unwrap();
        // The cursor is on the last line, so the last two lines are shown: a press on the top row lands on line 3.
        let p = Point::new(r.x + 30, r.y + 8);
        t.pointer(Pointer::Move(p));
        t.pointer(Pointer::Down(p));
        t.pointer(Pointer::Up(p));
        t.pointer(Pointer::Leave);
        t.update(&screen(), &THEME, Rect::new(0, 0, 300, 200));
        let (c, _) = t.input_cursor(a).unwrap();
        assert!(
            (text.find("l3").unwrap()..=text.find("l3").unwrap() + 2).contains(&c),
            "the cursor is on line 3: {c}"
        );
        // A press below the last line goes to the end of the last one.
        let q = Point::new(r.x + 200, r.bottom() - 2);
        t.pointer(Pointer::Move(q));
        t.pointer(Pointer::Down(q));
        t.pointer(Pointer::Up(q));
        t.pointer(Pointer::Leave);
        t.update(&screen(), &THEME, Rect::new(0, 0, 300, 200));
        assert_eq!(t.input_cursor(a).unwrap().0, text.len());
        // Every line is reachable: Up four times is the first line.
        for _ in 0..4 {
            t.key(crate::Key::Up);
        }
        assert_eq!(t.input_cursor(a).unwrap().0, 2, "line 0 column 2");
        // Undo takes back an edit that broke a line.
        t.key(crate::Key::Activate);
        assert!(t.text(a).unwrap().starts_with("l0\n\n") || t.text(a).unwrap().contains("l0\n"));
        t.edit(Edit::Undo);
        assert_eq!(t.text(a), Some(text));
    }

    #[test]
    fn a_text_area_never_overflows_its_cap_and_has_at_least_two_rows() {
        let (mut t, a) = area("", 1);
        assert!(t.rect(a).unwrap().h > 0);
        for _ in 0..(INPUT_CAP * 2) {
            t.key(crate::Key::Activate);
        }
        assert_eq!(t.text(a).map(str::len), Some(INPUT_CAP));
        t.edit(Edit::Newline);
        t.edit(Edit::Up(false));
        t.edit(Edit::Down(true));
        t.edit(Edit::SelectAll);
        t.edit(Edit::Newline);
        assert_eq!(t.text(a), Some("\n"));
        t.update(&screen(), &THEME, Rect::new(0, 0, 300, 200));
        let mut s = screen();
        t.paint(&mut s, &THEME).unwrap();
    }
}

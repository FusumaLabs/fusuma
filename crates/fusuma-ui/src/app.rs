//! What a platform needs from an application, so one app runs on a board, a desktop and a phone.

use fusuma_render::{Rect, Renderer};

use crate::{Edit, Key, NodeId, Pointer};

/// Snapshot of the focused editor. Offsets are UTF-8 bytes in committed `text`.
/// `owner` changes when focus moves to another field. The caret rectangle is
/// from the last layout, not necessarily the most recent mutation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditorState<'a> {
    /// Identity of the currently focused field.
    pub owner: NodeId,
    /// Focus-session identifier; an old session cannot edit after refocus.
    pub epoch: u64,
    /// Monotonic editor mutation generation within this tree instance's lifetime.
    /// An implementation must change this on every observable document or selection
    /// mutation, including a change subsequently reversed. It must not wrap.
    /// A clone or replacement requires a separate host session identity.
    pub generation: u64,
    /// Committed text, excluding any marked text.
    pub text: &'a str,
    /// Active end of the committed selection, in UTF-8 bytes.
    pub cursor: usize,
    /// Fixed end of the committed selection, in UTF-8 bytes.
    pub anchor: usize,
    /// Marked text, not yet committed. For single-line fields it visually replaces
    /// the committed byte range between `cursor` and `anchor`; those offsets do not change.
    pub preedit: &'a str,
    /// Active and fixed ends inside marked text, as UTF-8 grapheme-boundary offsets.
    pub preedit_selection: (usize, usize),
    /// Last-layout marked selection rectangles in screen pixels, before field clipping.
    /// `None` means unavailable, including for no marked text or four-span overflow;
    /// `Some(&[])` denotes a collapsed selection. May be stale after layout changes.
    pub preedit_rects: Option<&'a [Rect]>,
    /// Last-layout caret rectangle, if available.
    pub caret: Option<Rect>,
}

/// Values captured from a prior editor snapshot, used to reject mismatched edits.
/// `generation` also rejects edits restored to identical values in the same session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditorGuard<'a> {
    /// Expected focused field.
    pub owner: NodeId,
    /// Expected focus-session identifier.
    pub epoch: u64,
    /// Expected editor mutation generation.
    pub generation: u64,
    /// Exact expected committed text.
    pub text: &'a str,
    /// Expected active and fixed selection ends, in UTF-8 bytes.
    pub selection: (usize, usize),
    /// Expected marked text. Prevents overwriting a newer composition.
    pub preedit: &'a str,
    /// Expected marked selection, active end first.
    pub preedit_selection: (usize, usize),
}

/// Keyboard modifiers reported by the host. Control and Super are kept separate;
/// on macOS Super is the Command key. Alt is also known as Option.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    /// Shift is held.
    pub shift: bool,
    /// Control is held.
    pub control: bool,
    /// Alt or Option is held.
    pub alt: bool,
    /// Super, Windows, or Command is held.
    pub super_key: bool,
}

/// A layout-aware logical key, distinct from committed text and physical key positions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ShortcutKey {
    /// A single printable Unicode scalar as reported by the keyboard layout.
    Character(char),
    /// A numbered function key.
    Function(u8),
    /// Page up.
    PageUp,
    /// Page down.
    PageDown,
    /// Tab.
    Tab,
    /// Enter.
    Enter,
    /// Escape.
    Escape,
    /// Up arrow.
    Up,
    /// Down arrow.
    Down,
    /// Left arrow.
    Left,
    /// Right arrow.
    Right,
    /// Home.
    Home,
    /// End.
    End,
    /// Delete.
    Delete,
    /// Backspace.
    Backspace,
    /// Space.
    Space,
}

/// One logical key press offered to an application's shortcut handler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShortcutEvent {
    /// Logical key, interpreted using the active keyboard layout.
    pub key: ShortcutKey,
    /// Current keyboard modifiers.
    pub modifiers: Modifiers,
    /// Whether this press is an operating-system key repeat. Apps decide whether to repeat.
    pub repeat: bool,
}

/// An application, as a platform sees it. The platform owns the screen, the input devices and the clock; it
/// feeds events in, asks for frames, and picks the renderer. The app never names a renderer.
pub trait App {
    /// A pointer event (a finger or a mouse), in screen pixels.
    fn pointer(&mut self, event: Pointer);

    /// A key.
    fn key(&mut self, key: Key);

    /// Offer a logical key press to the application before normal navigation or text handling.
    /// Return `true` to consume it; the host must not also deliver its key or typed text.
    /// The desktop host does not offer shortcuts while an editable field owns focus or an IME
    /// is composing. Apps should check their own modal state before acting. Repeated presses
    /// are delivered with [`ShortcutEvent::repeat`] set; ignore them for one-shot commands.
    /// Some host-reserved keys, including desktop F11, are not offered. The default does not
    /// consume the event, preserving ordinary keyboard behavior.
    fn shortcut(&mut self, event: ShortcutEvent) -> bool {
        let _ = event;
        false
    }

    /// Text arrives: typed, pasted, or committed by an input method. A platform sends it for printable keys
    /// (and Space), instead of mapping them to [`Key`]s. The default ignores it.
    fn text(&mut self, text: &str) {
        let _ = text;
    }

    /// An edit command (Backspace, a cursor move, select all) for a focused text field.
    fn edit(&mut self, edit: Edit) {
        let _ = edit;
    }

    /// An input method is composing `text`, not yet committed; empty ends the composition.
    fn preedit(&mut self, text: &str) {
        let _ = text;
    }

    /// Focused editor state; `None` also means this application does not expose a document.
    fn editor_state(&self) -> Option<EditorState<'_>> {
        None
    }

    /// Screen-pixel caret for a UTF-8 grapheme boundary in the virtual document.
    /// `measure` must be the same renderer used for the last layout. Returns `None`
    /// for stale state, unsupported fields, ambiguous joins, or unavailable geometry.
    fn editor_caret<M: fusuma_render::Measure>(
        &self,
        _measure: &M,
        _guard: EditorGuard<'_>,
        _offset: usize,
    ) -> Option<Rect> {
        None
    }

    /// Screen-pixel rectangles for a virtual-document UTF-8 range, before ancestor
    /// clipping. Returns the number written, or `None` if unavailable or `out` is
    /// too small. On failure the contents of `out` must be ignored.
    fn editor_range_rects<M: fusuma_render::Measure>(
        &self,
        _measure: &M,
        _guard: EditorGuard<'_>,
        _range: core::ops::Range<usize>,
        _out: &mut [Rect],
    ) -> Option<usize> {
        None
    }

    /// Nearest virtual-document UTF-8 grapheme boundary to a screen-pixel point.
    /// Refuses points outside the field and ambiguous answers rather than guessing.
    fn editor_hit_test<M: fusuma_render::Measure>(
        &self,
        _measure: &M,
        _guard: EditorGuard<'_>,
        _point: fusuma_render::Point,
    ) -> Option<usize> {
        None
    }

    /// Select UTF-8 grapheme-boundary offsets in a still-current focused document.
    /// A matching focus session, generation, text, marked text and selection are required.
    /// Implementors exposing an editor must invalidate the generation on mutation.
    fn editor_select(&mut self, _guard: EditorGuard<'_>, _selection: (usize, usize)) -> bool {
        false
    }

    /// Replace a UTF-8 grapheme-boundary range in a still-current focused document.
    /// Refuses unrepresentable or filtered input instead of silently truncating it.
    fn editor_replace(
        &mut self,
        _guard: EditorGuard<'_>,
        _range: core::ops::Range<usize>,
        _text: &str,
    ) -> bool {
        false
    }

    /// Set marked text and its active/fixed selection ends at UTF-8 grapheme boundaries.
    /// Returns false for unsupported fields, invalid offsets or stale guards.
    fn editor_preedit(
        &mut self,
        _guard: EditorGuard<'_>,
        _text: &str,
        _selection: (usize, usize),
    ) -> bool {
        false
    }

    /// Whether typing means something now (a text field has the focus). A platform turns an input method on
    /// and off with it.
    fn wants_text(&self) -> bool {
        false
    }

    /// Milliseconds until the app next needs time to have passed even though nothing is moving (a message that hides, a
    /// press that becomes a long press), or `None` for no such thing. A platform sleeps until then instead of polling;
    /// the default says there is nothing.
    fn deadline(&self) -> Option<u32> {
        None
    }

    /// A way to wake the platform's loop from outside it: an app that waits for something the loop does not see (work on
    /// another thread, an answer from a server) calls it when that is there, and the platform then runs a frame. A
    /// platform that can be woken gives it once, before the first frame; an app with nothing to wait for drops it, which
    /// the default does.
    fn waker(&mut self, waker: core::task::Waker) {
        let _ = waker;
    }

    /// Where the next character will appear, so the platform can place an input method's candidate window.
    fn text_cursor(&self) -> Option<Rect> {
        None
    }

    /// The selected text, for a clipboard copy or cut (a cut is a copy then [`Edit::Backspace`]).
    fn selected_text(&self) -> Option<&str> {
        None
    }

    /// The shape of the screen is `shape` (rounded corners, a circle): content in a corner is cut off, so a layout keeps
    /// to the room [`Shape::safe_insets`](crate::Shape::safe_insets) leaves. A board sends it once at start; a rectangle never does, so the default
    /// does nothing.
    fn shape(&mut self, shape: crate::Shape) {
        let _ = shape;
    }

    /// The device is `screen`: its form factor, the glass's size, whether it reflects light and how it is driven. A
    /// platform that knows sends it once at start, before the first frame; an app that lays out by the class alone can
    /// ignore it, which the default does.
    fn screen(&mut self, screen: crate::Screen) {
        let _ = screen;
    }

    /// The settings ask for `palette` (`[theme] palette` and `accent` in `fusuma.toml`, the accent already put on
    /// it). A platform sends it once at start, before the first frame; an app that has its own colours can ignore
    /// it, which the default does.
    fn palette(&mut self, palette: crate::Palette) {
        let _ = palette;
    }

    /// The host's control density, sent before the first frame. Apps that do not use themes may ignore it.
    fn density(&mut self, density: crate::Density) {
        let _ = density;
    }

    /// The system (or the person) asks for the dark (`true`) or the light appearance. A host that knows sends it at start
    /// and when it changes; a board with one theme never does, so the default does nothing.
    fn appearance(&mut self, dark: bool) {
        let _ = dark;
    }

    /// The drawing area changed to `width` x `height` pixels, or the display's scale did (`scale_percent`: 100
    /// is one pixel per logical pixel). A window being resized or a phone being rotated calls this; a fixed
    /// screen never does, so the default does nothing.
    fn resized(&mut self, width: u32, height: u32, scale_percent: u32) {
        let _ = (width, height, scale_percent);
    }

    /// Time passes by `dt_ms`. Returns whether the app wants a frame.
    fn tick(&mut self, dt_ms: u32) -> bool;

    /// Lays out and draws what changed onto `renderer`, whose surface is the whole screen. Returns the
    /// rectangle that was redrawn, or `None` when nothing changed: the platform only has to show that part.
    ///
    /// # Errors
    /// The renderer's error.
    fn frame<R: Renderer>(&mut self, renderer: &mut R) -> Result<Option<Rect>, R::Error>;

    /// The separate rectangles the last [`frame`](Self::frame) drew, inside the one it returned. A platform that
    /// pays for every pixel it sends (a panel on a bus) shows these one by one instead of the whole rectangle,
    /// which spares what lies between them. Empty (the default) means: show the rectangle `frame` returned.
    fn frame_rects(&self) -> &[Rect] {
        &[]
    }

    /// What really changed in the last [`frame`](Self::frame), when that is less than the rectangle it returned: a renderer
    /// that draws everything each frame (the GPU) returns the whole screen, and a host reads back and presents only this.
    /// `None` (the default) means the rectangle `frame` returned.
    fn changed(&self) -> Option<Rect> {
        None
    }

    /// Says that the host fills the surfaces of the layer plan and calls [`paint_over`](Self::paint_over) and
    /// [`paint_overlays`](Self::paint_overlays) after each frame (see [`Tree::set_host_surfaces`](crate::Tree::set_host_surfaces)). The default does nothing.
    fn host_surfaces(&mut self, on: bool) {
        let _ = on;
    }

    /// Draws what is inside surface `id` over what the host put there, inside `region`; call it after the surface was
    /// filled. The default draws nothing.
    ///
    /// # Errors
    /// The renderer's error.
    fn paint_over<R: Renderer>(
        &mut self,
        renderer: &mut R,
        id: u32,
        region: Rect,
    ) -> Result<(), R::Error> {
        let _ = (renderer, id, region);
        Ok(())
    }

    /// Whether a wheel turn or a finger drag of `delta` pixels at `at` would move something of the app's: down a column
    /// (`horizontal` false) or along a row. A web page that frames the app keeps the turn for itself when it would not. The
    /// default says yes, so the app has every turn.
    fn scrolls_at(&self, at: fusuma_render::Point, horizontal: bool, delta: i32) -> bool {
        let _ = (at, horizontal, delta);
        true
    }

    /// Asks for the whole picture to be drawn again (the host lost what it showed: a GPU that kept failing). The default
    /// does nothing.
    fn redraw_all(&mut self) {}

    /// Draws again what is above everything (dialogs, menus, toasts) inside `region`, a place the host filled; call it
    /// last, once for each such place. The default draws nothing.
    ///
    /// # Errors
    /// The renderer's error.
    fn paint_overlays<R: Renderer>(
        &mut self,
        renderer: &mut R,
        region: Rect,
    ) -> Result<(), R::Error> {
        let _ = (renderer, region);
        Ok(())
    }

    /// Draws again what is above even the surfaces inside dialogs (toasts, a dragged item) inside `region`, a place such a
    /// surface was put in (a `Layer` with `above` set). The default draws nothing.
    ///
    /// # Errors
    /// The renderer's error.
    fn paint_topmost<R: Renderer>(
        &mut self,
        renderer: &mut R,
        region: Rect,
    ) -> Result<(), R::Error> {
        let _ = (renderer, region);
        Ok(())
    }

    /// The layers of the picture (see [`LayerPlan`](crate::LayerPlan)): the interface and the places the host fills itself
    /// (a video, a camera, a native view). `None` (the default) means the interface alone.
    fn layers(&self) -> Option<crate::LayerPlan> {
        None
    }

    /// Calls `visit` for every widget on the screen, in reading order (see [`Tree::semantics`](crate::Tree::semantics)): what a
    /// bridge to assistive technology describes. The default has none.
    fn semantics(&self, visit: &mut dyn FnMut(&crate::Semantic<'_>)) {
        let _ = visit;
    }

    /// Does what an assistive technology asks of a widget (see [`Tree::assist`](crate::Tree::assist)). The default does nothing.
    fn assist(&mut self, request: crate::Assist<'_>) -> crate::Assisted {
        let _ = request;
        crate::Assisted::Ignored
    }
}

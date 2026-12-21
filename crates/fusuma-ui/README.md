# fusuma-ui

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/FusumaLabs/fusuma/blob/main/LICENSE)

The core of the [Fusuma](https://github.com/FusumaLabs/fusuma) toolkit, designed for the smallest
target first: `no_std`, no allocator, no floating point. If it runs on an ESP32 it runs everywhere.

```toml
fusuma-ui = "0.3"
fusuma-render = "0.3"
sumie = { version = "0.3", features = ["alloc"] } # for the example below
```

No features are on by default. `box-model` adds layout rules, `alloc` lets the tree grow, `long-text` makes text
fields larger, and `check-layout` compares incremental layout with a full pass for debugging.

**A retained tree.** `Tree<N>` is a fixed-size arena of at most `N` nodes (rows, columns, labels,
buttons, checkboxes, radio buttons, list items, progress bars, spacers). Nodes keep their state between frames: text (inline, up to 32 bytes), hover,
pressed, an animation. The application changes them through methods (`set_text`, `set_enabled`,
`remove`, ...), each marking what needs redoing, with the request travelling up to the root so a pass
can tell from the top whether anything below needs it.

**Passes** run on that tree, in this order each frame:

| Pass | Call | What it does |
|---|---|---|
| events | `pointer(event)`, `key(key)` | the press target keeps the release; clicks are queued as actions; an unhandled event goes up to the parent |
| update | `update(renderer, theme, bounds)` | disabled state flows down, layout is redone if asked for, hover is refreshed against the new layout |
| animation | `advance(theme, dt_ms)` | steps only the widgets that asked for frames; says whether to keep drawing |
| paint | `paint(renderer, theme)` or `take_damage_in(screen)` then `paint_region(renderer, theme, area)` | draws through `fusuma_render::Renderer` on any backend; the second redraws only what changed |

**Text fields.** `text_input(parent, text)` is a single-line field of at most 64 bytes (`INPUT_CAP`) with a cursor and
a selection. A platform sends `Input::Text` for typed, pasted or committed text, `Input::Edit(Edit::...)` for Backspace
and cursor moves, and `Input::Preedit` while an input method composes; the app answers `wants_text` (turn the input
method on), `text_cursor` (where to put its window) and `selected_text` (what a copy takes). Changes send
`ActionKind::TextChanged`, Enter sends `Clicked`. Arrow movement, deletion and selection endpoints use extended
Unicode grapheme boundaries, independent of renderer; a programmatic byte cursor or renderer hit inside a grapheme
rounds down to its start. Editing re-segments around inserted or deleted text. Storage still truncates to a UTF-8
character boundary at capacity, and text input filters control characters as before. Graphemes are not necessarily
shaping clusters; ligatures and bidirectional caret affinity remain renderer-dependent.

**Paragraphs and ellipsis.** Soft wraps and inserted ellipses use extended grapheme-cluster boundaries (Unicode 18,
via `unicode-segmentation` 1.14) by default, without an allocator. A grapheme wider than the available width stays
whole and can be clipped; CRLF is one hard break. Ordinary word breaks remain space-based, not the full Unicode
line-breaking algorithm. Grapheme boundaries are not necessarily shaping-cluster or caret boundaries: in particular,
ligatures, complex shaping, bidi behavior and differing Unicode data versions require a renderer-aware layout seam.
Measurement and drawing currently shape each chosen line independently. If an ellipsis cannot be drawn, existing
behavior returns the original text to be clipped instead. Inline paragraphs retain only the longest complete-grapheme
prefix within `TEXT_CAP` bytes; omitted text does not produce a line-clamp ellipsis. A single larger grapheme is omitted
entirely. Use the static-text paragraph for longer static text. These limitations also apply to cell rendering.

**Dialogs.** `dialog(parent, style)` adds a closed modal panel with your content as its children; `open_dialog` shows it
centred over a dimmed screen, `close_dialog` hides it. While it is open nothing behind it can be pressed, scrolled or
focused, the focus moves into it and returns on close. A press outside it, or `Key::Cancel` (Escape on a desktop), sends
`ActionKind::Dismissed`; the toolkit never closes one by itself.

**Scrolling.** `scroll(parent, style)` is a column that clips its children and shows a window onto them; give it a
height. A drag scrolls it (a press that moves less than 8 px is still a click), `Pointer::Wheel(point, dy)` scrolls the
container under the point, and moving the focus with the keys scrolls the widget into view. `scroll_to`, `scroll_offset`
and `scroll_max` read and set it. A scrollbar shows the position.

**Keyboard and focus.** Buttons, checkboxes, radio buttons and list items can take the focus. `key(Key::Next)`
and `Prev` (Tab) walk them in drawing order, `Down` and `Up` do too and also choose in a group of radio
buttons, `Activate` presses the focused one. A touch or a click focuses without drawing the ring; a key
draws it. Radio buttons (and list items) that share a parent are one group.

**Layout** is flex-like, in whole pixels: sizes are `Content`, `Fixed` or `Fill(weight)`, containers
have padding, a gap and a cross-axis alignment. Text is measured through the renderer, so the same
tree lays out the same on every backend. The box model (feature `box-model`) adds min and max sizes, margins (auto too), shrink,
percent lengths, spans and named areas in a grid, dense auto-flow (with `alloc`), pinned children, `justify-self`, reverse flows,
`align-content`, content widths, sticky children and scroll snap; popovers, tooltips and hover cards are placed against an anchor. Rows,
columns and grids are checked against Taffy by oracle tests, and fuzzed. Layout is about 1.5x faster than Taffy from scratch, 8 to 15x
on a change, with no allocation (`docs/ROADMAP.md` has the numbers).

**Theme** is plain tokens: colours as semantic roles, spacing, radii, text sizes and motion times,
with a neutral default dark and light theme (blue-grey, one accent colour, no brand). Widgets read only from the theme, so a design system can
replace it.

```rust
use fusuma_ui::{ButtonVariant, CrossAlign, Pointer, Style, TextRole, Theme, Tree};
use fusuma_render::{Point, Rect, Renderer};

let theme = Theme::DARK;
let mut tree = Tree::<8>::new();
let root = tree
    .column(None, Style::new().padding(theme.spacing.md).gap(theme.spacing.sm).align(CrossAlign::Center))
    .unwrap();
tree.label(Some(root), "Hello", TextRole::Title).unwrap();
let ok = tree.button(Some(root), "OK", ButtonVariant::Primary).unwrap();

let mut screen = sumie::new(160, 120).unwrap();
let bounds = Rect::new(0, 0, 160, 120);

// One frame: update, then draw what changed.
tree.update(&screen, &theme, bounds);
if tree.needs_frame() {
    screen.clear(theme.colors.background).unwrap();
    tree.paint(&mut screen, &theme).unwrap();
}

// A tap: down, up, then leave (a lifted finger hovers over nothing).
let r = tree.rect(ok).unwrap();
let tap = Point::new(r.x + 5, r.y + 5);
for e in [Pointer::Down(tap), Pointer::Up(tap), Pointer::Leave] {
    tree.pointer(e);
}
let action = tree.pop_action().unwrap();
assert_eq!(action.source, ok);
```

## Licence

MIT.

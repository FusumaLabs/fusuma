# Layout against CSS

A source-level map of selected Fusuma layout capabilities to CSS concepts, not a CSS conformance claim. There is no CSS parser:
the words are builder methods on `fusuma_ui::Style` (the layout words are `tsubo::style`, re-exported), so this is a map from
what you know to what to call.

Two crates share the work:

- **`tsubo`** (`crates/tsubo`): pure layout over any tree you give it, `no_std`, no dependencies, no recursion.
  Flex rows and columns, wrapping, grids, pins, anchors. It knows nothing about widgets or drawing.
- **`fusuma-ui`** (`crates/fusuma-ui`): the retained tree, the widgets, scrolling, sticky and snap, the screen-level policy
  (`Screen::responsive`). Its `Style` is the one place the words are set.

Some things need the `box-model` feature of `fusuma-ui` (every node grows by 16 bytes with it); a chip leaves it off.

Legend: **yes**, **partly** (what is missing is said), **no, by choice**, **no, worth having**.

## CSS Flexible Box Layout Level 1

| CSS | Fusuma | Where |
|---|---|---|
| `display: flex`, `flex-direction` row / column | yes: `Tree::row`, `Tree::column` | `tsubo/src/flex.rs`, `tsubo/src/tree.rs` |
| `row-reverse`, `column-reverse` | yes: `Style::reverse` (not in a scroll container) | `fusuma-ui/src/tree.rs` |
| `flex-wrap` | partly: row flows; `Tree::column_flow` wraps at a fixed height or an intrinsic height with a finite `max-height`; unresolved heights use row flow | `tsubo/src/wrap.rs`, `fusuma-ui/src/tree.rs` |
| `wrap-reverse` | no, worth having only with a use | |
| `flex-grow`, `flex-shrink`, `flex-basis` | yes: `Length::Fill(weight)`, `Style::shrink`, `Style::basis` | `tsubo/src/flex.rs` |
| `order` | no, by choice: there is no style bit left | |
| `justify-content` | yes: `Style::justify` (`Start`, `Center`, `End`, `SpaceBetween`, `SpaceAround`, `SpaceEvenly`) | `tsubo/src/style.rs` |
| `align-items`, `align-self` | yes: `CrossAlign`, `SelfAlign` (incl. `Baseline`) | `tsubo/src/style.rs` |
| `align-content` | partly: wrapping flow and grid auto-row distribution via `Style::align_content` | `box-model`; `fusuma-ui/src/tree.rs` |
| `gap`, `row-gap`, `column-gap` | yes: `Style::gap`, `row_gap` | |
| `min-width`, `max-width`, `min-height`, `max-height` | yes: `Style::min_size`, `max_size`, and percent forms | `box-model` |
| auto margins | yes: `Style::margin_auto(left, top, right, bottom)` | `box-model` |
| `margin` per side | yes: `Style::margin_sides(left, top, right, bottom)`; fixed `u8` pixels, last of it and `margin` wins | `box-model`; `fusuma-ui/src/tree.rs` |
| `padding` per side | yes: `Style::padding_sides` | |

## CSS Grid Layout Level 1 (and 2 where noted)

| CSS | Fusuma | Where |
|---|---|---|
| `display: grid`, `grid-template-columns` | partly: `Tree::grid` supports equal columns; `grid_tracks` takes the first eight fixed, auto, fill or fixed/fixed `Track::minmax` columns. `tsubo::tree::layout_extended` is an opt-in, caller-workspace root grid with borrowed fixed/`minmax(fixed, fr)` column and row templates, column spans and nested compact subtrees; `layout_extended_many` takes the same templates for any number of named grids in one subtree, each one still caller-owned and fully preflighted; `layout_extended_many_indexed` optionally trades caller-owned index slots for faster lookups when node IDs are ordered | `tsubo/src/wrap.rs` (`Cells`), `style::Track`, `tsubo/src/tree.rs` |
| `repeat(auto-fill, ...)`, `auto-fit` | partly: `auto_fill` counts fitting equal columns; `auto_fit` counts occupied columns for ordinary single-track, auto-placed children at a definite width. Callers must omit an empty grid and build the returned number of equal flexible columns; explicit placement, spans, implicit columns and general CSS track-list semantics are not handled. | `tsubo/src/areas.rs` |
| `grid-column` / `grid-row` spans | yes: `Style::span` | |
| `grid-template-areas` | yes: `Areas` | `tsubo/src/areas.rs` |
| `grid-auto-flow: row dense` | `Style::dense`: 2–16 columns in the alloc toolkit (`box-model`); standalone Tsubo uses caller-supplied row scratch. Toolkit column spans are 1–15. | `tsubo/src/dense.rs` |
| `justify-items`, `align-items`, `justify-self` | yes: `Style::justify_items`, `justify_self` | |
| `align-content`, `justify-content` on the tracks | partly: auto-row `align_content`; not general track distribution | `box-model`; `fusuma-ui/src/tree.rs` |
| `subgrid` (Level 2) | no, by choice | |
| `masonry` | no | |

An explicitly fixed- or percentage-width grid item keeps its width when its grid area is narrower; the item can overflow rather than being shrunk to the track. This deliberately changes the prior walk behavior, which clamped explicit widths to the cell. Auto and intrinsic sizing retain the old clamp, and the standalone `wrap::in_cell` and `tree::grid_cell_with_auto` helpers retain their previous contract. Auto margins consume only positive free space. For an explicitly sized overflowing item without auto margins, center and end alignment use signed offsets instead of forcing inline-start. RTL mirrors inline-start in the toolkit walk; generic RTL is a separate open feature.

`Track::minmax(min, max)` accepts fixed pixel bounds at most 127 and returns `None` for larger inputs; if the minimum exceeds the maximum, the minimum wins. Growth is supported in definite grids and intrinsic grids without fill tracks. An intrinsic grid consisting only of fixed, fixed/fixed minmax and fill columns grows each minmax column to its fixed maximum before resolving the fill fraction; mixtures involving auto and fill columns and row tracks remain incomplete. It does **not** express CSS `minmax(240px, 1fr)`. A simple equal-column grid can have up to 255 columns; compact `grid_tracks` takes eight, dense packing takes sixteen, and row-span placement has an additional column-16 limit. The opt-in Tsubo extended-tree APIs accept wider borrowed templates and single-row items, but reject multi-row spans crossing that limit before changing tree geometry; this is not a public extended-template API for the toolkit walk. These are different limits, not a universal eight-column cap. See the [engine gaps plan](plans/ASTRA-ENGINE-GAPS.md) for the reported intrinsic-span discrepancies and verification gates.

## CSS Box Sizing and Box Model

| CSS | Fusuma | Where |
|---|---|---|
| `width`, `height`: length, `%`, `auto` | yes: `Length::{Fixed, Fill, Content, Percent}` | `tsubo/src/style.rs` |
| `min-content`, `max-content`, `fit-content()` | partly: `Intrinsic`, `Style::fit_content`; not complete CSS intrinsic track sizing | `tsubo/src/style.rs` |
| `aspect-ratio` | yes: `Style::aspect` | |
| `box-sizing` | border-box only | |
| margin collapse | no, by choice | |
| `calc()`, `clamp()` | no, by choice (a number is computed by the app) | |

## CSS Positioned Layout

| CSS | Fusuma | Where |
|---|---|---|
| `position: absolute` with `top`/`left`/`right`/`bottom` | yes: `Pin::{TopLeft, TopRight, BottomLeft, BottomRight}` | `tsubo/src/pin.rs` |
| `inset` with equal sides, `margin: auto` centring | yes: `Pin::{Center, Top, Bottom, Left, Right}`; a fill keeps the offset free on both sides | `tsubo/src/pin.rs` |
| `position: sticky` | yes: `Style::sticky`, `sticky_bottom` (in a scroll container) | `fusuma-ui/src/tree.rs` |
| `position: fixed`, `z-index` | partly: dialogs, menus and toasts are layers over the page; no free `z-index` | `fusuma-ui/src/dialog.rs` |
| `float`, `clear` | no, by choice | |

## CSS Anchor Positioning

| CSS | Fusuma | Where |
|---|---|---|
| `position-anchor`, `anchor()`, `position-try` fallbacks | yes: popovers and tooltips placed on a side and an alignment, flipped to fit | `tsubo/src/anchor.rs`, `fusuma-ui/src/anchor.rs` |

## CSS Overflow and Scroll Snap

| CSS | Fusuma | Where |
|---|---|---|
| `overflow-y: auto / scroll` | yes: `Tree::scroll` (a column), wheel, drag, fling, bars | `fusuma-ui/src/scrollphys.rs`, `scrollbar.rs` |
| `overflow-x: auto / scroll` | yes: `Tree::scroll_x`, `fusuma::scroll_x` (left to right; drag, fling, snap, bar along the bottom) | `fusuma-ui/src/scrollx.rs` (tests), `layout.rs` |
| `scroll-snap-type: y mandatory` | yes: `Style::snap` | `fusuma-ui/src/tree.rs` |
| `scroll-snap-type: x mandatory` | yes: `Style::snap` on a row of cards | `fusuma-ui/src/scrollphys.rs` |
| `overscroll-behavior`, rubber band | yes: `fusuma_anim::rubber_band` | |
| `overflow: hidden` | yes: clip to the box (rounded too) | |

## CSS Text, Writing Modes, Bidi

| CSS | Fusuma | Where |
|---|---|---|
| `text-overflow: ellipsis` | partly: a label, a button, a tab and a list item end in `…` (pixels); a label ends in `~`/`…` in cells; paragraphs and cell buttons still clip | `fusuma-ui/src/ellipsis.rs` |
| `-webkit-line-clamp` | no, worth having for paragraphs | |
| `white-space`, wrapping, `overflow-wrap` | yes: paragraphs wrap at spaces and break long words | `fusuma-text` |
| `direction: rtl`, bidi | partly: right-to-left rows, flows and grids and text bidi; not general logical properties or vertical writing | `fusuma-ui/src/layout.rs`, `fusuma-text` |
| `writing-mode: vertical-*` | no, by choice | |
| `columns` (multi-column) | no, by choice | |

## CSS Display and Containment

| CSS | Fusuma | Where |
|---|---|---|
| `display: none` | yes: a hidden node and its subtree take no room (`Tree::set_hidden`) | `fusuma-ui/src/hidden.rs` |
| `visibility: hidden` | partly: through fade to zero | |
| container queries | no, by choice: `Screen::responsive` (height class, navigation, margins, columns) covers the screen case | `fusuma-ui/src/responsive.rs` |
| media queries | the screen is the one value: `Screen`, `FormFactor`, `HeightClass` | `fusuma-ui/src/screen.rs` |

## What to build next

The [engine gaps plan](plans/ASTRA-ENGINE-GAPS.md) prioritizes verified intrinsic-grid discrepancies first, then staged opt-in track and layout capabilities. Separate no-alloc, bounded-storage and node-size constraints remain part of each design. This map does not imply full CSS layout, text, parsing, cascade or browser equivalence.

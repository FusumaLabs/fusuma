# Elevation: plan (2026-12-11)

## What exists

`crates/fusuma-ui/src/elevation.rs`:

- `Elevation::{Flat, Raised, Lifted}` on a box (`Style::elevation`, `elevated(level, children)`, `.elevation(level)`).
- `ElevationStyle::{Off, Sheets, Blur}` on the theme, with `Theme::elevation_blur` (softness) and `Theme::elevation`
  (pixels, for floating panels).
- `paint_elevation` draws sheets or one `Shadow::drop(blur, dy, alpha)`.

## What is missing against Material 3

| Material 3 | Fusuma today |
|---|---|
| 6 levels (0, 1, 3, 6, 8, 12 dp) | 3 |
| Two shadows a level: key (sharp, offset) and ambient (wide, faint) | one |
| Tonal elevation: the surface takes a tint with height; in dark mode this is what shows | none |
| A shadow colour token | black, alpha picked by `r + g + b < 384` |
| The shadow is outside the box and takes no room | the box is drawn `margin()` (5 or 10 px) inside its place: a card with elevation is smaller than one without |
| Elevation follows state: hover +1, press back, drag to level 4, animated | fixed |
| Components have a level by role (card 1, menu 2, dialog 3, FAB 3) | dialog, menu and toast only |
| Scrim under modal surfaces | to check in `dialog.rs` |
| Smooth blur | integer renderer: yes. Vello: 12 stacked boxes |

Two parallel settings also exist for the same thing (`Theme::elevation` with `PanelStyle::shadow`, and
`ElevationStyle`). One has to go.

## Where it goes past Material

Material 3 is the floor: six levels, a key and an ambient shadow, tone. On top of it, each a field of the spec or a
duty of `sumie`, none a new concept for the app:

| | Material 3 | Here |
|---|---|---|
| The blur | an approximation that differs by platform | the true blurred shape in closed form, the same picture on a CPU, a GPU and a chip |
| The shape | a rounded rectangle | any `Shape`: corners each, squircle, circle, pill; a path casts its outline (after SUMIE S6) |
| The light | fixed, from above | `light = [dx, dy]` in the design: the key shadow's direction |
| The colour | black, or one shadow colour | key and ambient colours each; a **glow** is a level whose shadow is the accent colour with no offset |
| A translucent surface | shows its own shadow through it | the shadow is cut under the box |
| Room | a shadow is cut by the parent's bounds unless the parent leaves room | no room taken, drawn outside the box, damage follows it |
| Change of level | a fade between two fixed shadows | offset, blur, spread and alpha each move on the design's spring |
| Inner | none | `inset = true` on a level: the shadow falls inside (wells, pressed fields) |
| Small machines | none | the same level as sheets or an outline, by the design, on e-paper and text screens |

`light`, the two colours and `inset` join `ElevationSpec`; glow and inset get a conformance case each.

## The rule kept

**How high a box sits is the app's. How that looks is the theme's.** A design can show height as a shadow, as tone, as
stacked sheets (e-paper), as a brighter outline (Cyberdeck) or not at all. The app never names a blur.

## API

### The level (app side)

```rust
/// How far a box lifts off what is under it: six levels, as Material 3.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Elevation { #[default] L0, L1, L2, L3, L4, L5 }

impl Elevation {
    pub const FLAT: Self = Self::L0;
    pub const CARD: Self = Self::L1;     // a card, a tile
    pub const MENU: Self = Self::L2;     // a menu, a popover, a tooltip, a bar over scrolled content
    pub const DIALOG: Self = Self::L3;   // a dialog, a sheet, a floating button
    pub const HOVER: Self = Self::L4;    // the most a hovered floating thing gets
    pub const DRAG: Self = Self::L5;     // what is being dragged

    /// One level up or down, held at the ends.
    pub const fn up(self) -> Self;
    pub const fn down(self) -> Self;
    pub const fn index(self) -> usize;
}
```

It stays one byte in `Style`, so `Node` does not grow.

### In a view

```rust
card((text("Plain"),));                               // the design's level for a card
card((text("Higher"),)).elevation(Elevation::L3);     // fixed
card((text("Tap me"),))
    .on_press(Msg::Open)
    .rise(Rise::Hover);                               // rests at its level, +1 hovered, back when pressed
row_of_tiles.rise(Rise::Drag);                        // L5 while dragged (with `dnd`)
elevated(Elevation::MENU, (..));                      // as today
```

```rust
/// How a box's level follows what the pointer does. Two bits in `Style.flags`. (Not `Lift`: that is the component trait.)
pub enum Rise { None, Hover, Drag, HoverAndDrag }
```

The step between levels is animated by the tree (see "State and motion"). The view sets a level and a `Rise`; it never
sets a frame.

### The look (theme side, data)

`design/systems/<id>.toml`:

```toml
[elevation]
style  = "shadow+tone"      # off | sheets | outline | shadow | tone | shadow+tone
color  = "shadow"           # a palette token; black when absent
tint   = "primary"          # the colour the surface moves toward
softness = 1000             # thousandths, the person's setting scales it

# One row a level, L1 to L5. key and ambient: dy, blur, spread, alpha (0 to 255). tone: thousandths of tint.
levels = [
  { key = [1, 2, 0, 77], ambient = [1, 3, 1, 38],  tone = 50,  sheets = 1 },
  { key = [1, 2, 0, 77], ambient = [2, 6, 2, 38],  tone = 80,  sheets = 2 },
  { key = [1, 3, 0, 77], ambient = [4, 8, 3, 38],  tone = 110, sheets = 3 },
  { key = [2, 3, 0, 77], ambient = [6, 10, 4, 38], tone = 120, sheets = 5 },
  { key = [4, 4, 0, 77], ambient = [8, 12, 6, 38], tone = 140, sheets = 7 },
]
```

(The numbers above are Material 3's own shadow and tint tokens; the Fusuma, Cyberdeck and Glass designs write their own.)

`nu scripts/design.nu generate` writes it to `generated.rs` as:

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cast { pub dy: i8, pub blur: u8, pub spread: i8, pub alpha: u8 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Height { pub key: Cast, pub ambient: Cast, pub tone: u16, pub sheets: u8 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ElevationSpec {
    pub style: ElevationStyle,
    pub color: Color,
    pub tint: Color,
    pub softness: u16,
    pub levels: [Height; 5],
}

impl ElevationSpec {
    /// How far anything drawn for `level` reaches past the box, in pixels: what damage and culling add.
    pub const fn reach(&self, level: Elevation) -> u32;
    /// The surface colour at `level`: `surface` moved toward the tint.
    pub const fn surface(&self, surface: Color, level: Elevation) -> Color;
    /// This spec where greys do not show (e-paper): shadow and tone become sheets.
    pub const fn flat(self) -> Self;
}
```

`Theme` gets one field, `elevation: ElevationSpec`, in place of `elevation`, `elevation_style` and `elevation_blur`.
`PanelStyle::shadow` goes: a dialog is `Elevation::DIALOG`, a menu `MENU`, a toast `MENU`.

`ElevationStyle` as bits: `SHADOW`, `TONE`, `SHEETS`, `OUTLINE`. `outline` is new: the border gets stronger with height
(for Cyberdeck, which has no shadows by design).

### Components get a level by role

`design/components.toml` gains `elevation = "card"` on the entries that lift (card, menu, popover, tooltip, dialog, sheet,
drawer, toast, fab, nav_pane when it floats, a dragged row, a bar that sticks). `design_catalog.rs` fails when a component
with `size/elevation` in its tokens sets no level.

### Renderer

```rust
// fusuma-render: no new method. `draw_shadow` is called twice (ambient, then key).
// One new default method, so a backend can draw both in one pass:
fn draw_elevation(&mut self, rect: Rect, radius: u32, key: Shadow, ambient: Shadow) -> Result<(), Self::Error> {
    self.draw_shadow(rect, radius, ambient)?;
    self.draw_shadow(rect, radius, key)
}
```

- **Vello (CPU and GPU):** override `draw_shadow` with `fill_blurred_rounded_rect(rect, radius, std_dev)`, `std_dev` =
  `blur / 2`, the rect moved by the offset and grown by the spread. Both crates have it at 0.4. Add to the conformance
  suite: the fall-off is monotonic with no step larger than 2/255 between neighbours (the stacked boxes fail this).
- **Integer:** `soft.rs` already does one pass. Add the spread and draw two.
- **No alpha (e-paper, mono):** `flat()`, sheets.
- **The box hides its own shadow.** Today the shadow is drawn whole and the box over it. With a translucent surface
  (Glass, Frost) the shadow shows through the box. Cut it: `clip` to the outside of the box (even-odd ring) where the
  backend can clip a path, else skip the inner part in `soft.rs` (it knows the box). A conformance case: a 50 % box over
  white with a shadow has the same centre pixel as without one.

## Layout and damage: the real change

**A shadow takes no room.** `Elevation::margin` leaves `Style::pad`. A card is the same size at every level.

What then has to hold:

1. **Ink rectangle.** `Tree::ink(i)` is `rect` grown by `theme.elevation.reach(level)` (0 for `L0` or style off). The
   tree already keeps `shadow_reach` for toasts; this is the same idea for every node, and `shadow_reach` goes.
2. **Damage uses ink.** Where a node's rect is added to the damage (`request`, `set_rect` old and new, `remove`,
   `invalidate`, a change of level), add its ink rect.
3. **Painting uses ink.** In the paint walk, `seen` tests `ink(i)` against the region, not `rect` (`paint.rs`, the
   `seen` closure). The walk visits every node and tests each, so a child's shadow outside its parent's rect is still
   found. Check the same in `clip_to_viewports`, `Pieces` and the pixel-shift scroll (`scrollshift.rs`): the strip that
   comes into view must draw the shadows that reach into it.
4. **What is under the shadow is drawn first.** Damage of the ink rect redraws everything that meets it in tree order,
   so the page under a shadow is there before the shadow. A sibling drawn later covers the shadow of an earlier one, as
   in CSS and Compose.
5. **Clips cut shadows**, as in CSS (`overflow: hidden`) and Compose. A card at the edge of a scroll container loses the
   part of its shadow outside. The fix is the app's: padding in the container. `fusuma-doctor` can warn: an elevated
   child whose ink leaves a clipping parent.
6. **An opaque box covers only its rect** for the "already covered" test in `add_damage`; its shadow covers nothing.
7. **Hit testing** does not change: a shadow is not the box.
8. **Order.** Elevation is not z-order. What floats (dialogs, popovers, toasts, a dragged row) is already drawn on top
   by `paint_topmost`. Not added: a `z_index`.

Every gallery frame moves by 5 or 10 px where a card had a level. The 14-width frame test and the screenshots are made
again once.

## Tone

With `TONE`, `Theme::surface_in(class, surface)` takes the node's level and returns `spec.surface(colour, level)`. In a
dark theme the tone is the main sign of height; the designs' dark modes set `shadow` alpha low and `tone` as Material
does. Text on the surface keeps its contrast: `design.nu check` computes it for every level and fails under 4.5:1.

## State and motion

- The node keeps the level it shows now as a fixed-point value in the animation slot it already has for springs or
  fades (to check: which slot; if none is free, the shown level is `level` in 3 bits plus a 5-bit phase in the spare
  byte beside `elevation`). No growth of `Node`.
- `Rise::Hover`: hovered → `level.up()`, pressed → `level`. `Rise::Drag`: dragged → `DRAG`. From `event.rs`, where
  hover and press are already known.
- The step is a `fusuma-anim` curve from the theme (`motion.elevation`, 150 ms standard by default; 0 with reduced
  motion). Each frame of it damages the ink rect of the higher level.
- The renderer is given the two shadows interpolated between the levels' `Cast`s.
- Touch has no hover: on a phone only press and drag change the level.

## Scrim

One token, `elevation.scrim = [color, alpha]`. `dialog.rs` draws it under modal surfaces; a sheet and a drawer use the
same. Faded with the dialog's own transition.

## Phases

Each ends with the gate, mutation checks and a ROADMAP line.

1. **Real shadows, in `sumie`** ([SUMIE.md](SUMIE.md) S2 on the CPU, S3 on the GPU; nothing on Vello). As Material has
   them: two shadows a level, a key one (offset down, sharper) and an ambient one (no offset, wide, faint), each a true
   blurred rounded box in closed form, with spread, cut under a translucent box. The conformance case for smoothness
   (alpha falls monotonically, no step over 2/255) lives in `fusuma-render` and `sumie` must pass it. Phases 2 to 7 do
   not wait: until `sumie` is the default, a desktop shows them with Vello's stacked boxes.
2. **Six levels and the spec as data**. `Elevation` L0 to L5 with role constants; `[elevation]` in the
   three system files; generator, `ElevationSpec`, tokens, Figma build and `verify`; `Theme` fields merged;
   `PanelStyle::shadow` removed; key and ambient drawn; `outline` style. Old `Raised` → `CARD`, `Lifted` → `DIALOG`.
3. **No room taken** (the risky one). `ink`, damage, paint, scroll shift, toasts on the general path;
   `check-layout` extended: after a frame drawn by damage, the picture equals one drawn whole (the integer renderer makes
   this exact). Fuzz op: set a random level on a random node, then compare. Gallery frames and screenshots redone.
4. **Tone**. `surface_in` with a level; contrast check in `design.nu`; dark modes of the three designs.
5. **State and motion**. `Rise`, the animated step, drag. Simulator test: hover a card, read the pixel
   under its edge at three times.
6. **Roles, scrim, gallery**. Levels in `components.toml`; the catalog check; an Elevation page that shows L0 to
   L5 in each style, light and dark, with a hover card and a drag row; `fusuma-doctor` warning for clipped shadows.
7. **Cells and e-paper**. Text UI: a level is a shade character at the right and bottom edge or nothing, by
   `CellTheme`. E-paper: sheets, checked in a rendered frame.


## Tests that must exist

- `reach` is never smaller than what either shadow draws: for every level of every system, draw on white and find the
  farthest changed pixel (integer renderer, exact).
- A frame drawn by damage equals a frame drawn whole after: a level change, a move, a removal, a scroll by shift.
- A card is the same size at L0 and L5.
- The shadow does not show through a 50 % surface.
- Tone: the surface at L3 in the dark theme is lighter than at L0; text contrast holds.
- Hover raises one level and comes back; reduced motion makes it one frame.
- No allocation in a session that animates levels (the existing zero-allocation test).

## Open questions

- Does a level above L0 imply a background? Today `paint_node` draws elevation only when the node has a surface colour.
  Proposal: yes, a lifted box with no background gets `Surface::Raised`.
- A light direction other than straight down (a per-design `light = [dx, dy]`)? Cheap to add to `Cast`; left out until a
  design asks.
- Shadows of shapes that are not rounded boxes (a FAB circle is a rounded box; a path is not). Needs the renderer of
  [SUMIE.md](SUMIE.md); until then a path casts its bounding rounded box.

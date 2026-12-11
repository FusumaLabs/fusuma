# Motion: plan (2026-12-11)

Read [README.md](README.md) first. This plan depends on [SUMI.md](SUMI.md) for transforms (R0) and kept
layers (R4), and shares its rule with [ELEVATION.md](ELEVATION.md): **the app says what changed, the design says how
it moves.**

## What exists

Read from the public items and module docs, not from every body. Verify before building on a detail.

**`fusuma-anim`** (4 000 lines, `no_std`, fixed point `Fx`, no allocation): the drivers.

| Kind | Items |
|---|---|
| Physics | `Spring` and `SpringConfig` (`new`, `from_response`, `set_target`, `impulse`), `Chain<N>` (springs that follow), `Decay` (fling), `Bounce`, `Stretch`, `rubber_band`, `snap_page`, `Touch` (velocity of a finger, one axis) |
| Timed | `Tween`, `Easing`, `Bezier`, `Keyframes<N>`, `Clip` (segments with `then`, `delay`, `repeat`, `forever`, `ping_pong`, `stagger`; presets `fade`, `slide`, `pop`, `shake`) |
| Procedural | `wander`, `wander_between`, `drift`, `Shake`, `damp` |
| Running | `Animator<N>` (fixed slots, `Full` when none is free) |

**`fusuma-ui`**: what the tree moves by itself.

| File | What |
|---|---|
| `springs.rs` | a node on a spring: `animate_to`, `animate_in`, `animate_out`, FLIP (`flip_begin`, `flip_end`, `flip_arm`), `move_shared` |
| `transition.rs` | `slide_in`, `slide_out` from an `Edge` |
| `scrollphys.rs` | rubber band, fling, spring back, snap |
| `anim.rs` | the pass that steps only widgets that asked for frames; `button_blend` |
| `dialog.rs`, `toast.rs` | their own eased slide and fade |
| `theme.rs` | `MotionTimes { fast_ms, normal_ms, slow_ms, bar_hold_ms, bar_fade_ms }`, `MotionBudget { Full, Reduced, Off }` |

**`fusuma`**: `animate(view, to, spring)`, `flipping(spring, view)`, node fades, `nav_pane` on a spring.

**Design data**: `[motion]` in `design/systems/*.toml` holds five durations. No curves, no springs, no rules.

## What is missing

1. **What can move.** Today: offset, opacity, scroll, a few widget blends. Missing: scale, rotation, blur, elevation,
   corner radius, colour, a border's angle, shader uniforms.
2. **Motion as data.** A spring is passed by the app (`animate(view, to, spring)`); a dialog's motion is written in
   `dialog.rs`. A design cannot say "dialogs pop, menus fade, Cyberdeck snaps".
3. **Enter and exit for any view**, from the view layer. The tree has `animate_in` and `animate_out`; a view that
   leaves has no general way to stay until its exit ends (ROADMAP: no teardown hook).
4. **Two axes.** `Touch` and `Spring` are one axis; a card that is thrown needs both, with one velocity.
5. **Moving costs a redraw of what moves.** A slide redraws the subtree each frame.

## Design

### Tokens

```toml
[motion]
fast = 100
normal = 240
slow = 420

[motion.curves]                       # name = x1, y1, x2, y2 in thousandths (Hyprland's `bezier`)
standard   = [200, 0, 0, 1000]
emphasized = [50, 700, 100, 1000]
overshoot  = [50, 900, 100, 1050]

[motion.springs]                      # name = response ms, damping ratio in thousandths
soft   = [350, 800]
snappy = [200, 900]
bouncy = [400, 550]

[motion.rules]                        # role = what happens, and by which curve or spring
"dialog.enter"  = { kind = "pop",   from = 800, by = "bouncy" }
"dialog.exit"   = { kind = "fade",  by = "standard", ms = "fast" }
"menu.enter"    = { kind = "pop",   from = 950, by = "snappy" }
"page.enter"    = { kind = "slide", edge = "end", by = "emphasized", ms = "slow" }
"toast.enter"   = { kind = "slide", edge = "bottom", by = "soft" }
"list.enter"    = { kind = "fade",  by = "standard", stagger = 30 }
"card.hover"    = { kind = "lift",  by = "snappy" }
"button.press"  = { kind = "scale", to = 970, by = "snappy" }
"border.active" = { kind = "angle", loop_ms = 4000 }
```

Generated to `generated.rs` as `MotionSpec { times, curves: [Bezier; N], springs: [SpringConfig; N], rules: [Rule; N] }`
with `Rule { role: Role, kind: Kind, by: By, .. }`, all `Copy`, no allocation. `design.nu check` fails on a rule that
names a missing curve or spring. `MotionBudget::Reduced` halves times; `Off` makes every rule one frame, and a spring
snaps.

### In a view

```rust
dialog(..)                                   // its role's rules apply; the app writes nothing
card(..).enter(Enter::Pop).exit(Exit::Fade)  // a kind chosen by the app; the curve is still the design's
list.stagger()                               // children enter one after another by the rule's step
view.motion(Role::Page)                      // take another role's rules
view.scale(Permille(970))                    // a value; the tree carries the node there by the rule in force
view.rotate(Degrees(4))
animate(view, to, spring)                    // stays, for motion the app owns
```

A value set in `view` is a **target**. The tree moves the node from where it is, at the speed it has, as `springs.rs`
does for offsets today. `view` runs once for a new target, not once a frame.

### What moves, and where it is kept

```rust
pub enum Prop { Offset, Scale, Rotate, Opacity, Blur, Level, Radius, Color, Angle, Uniform(u8) }
```

A node in motion has an entry in a side table (`Tree::motions`, fixed capacity as `springs` has now), not fields in
`Node`: `Node` does not grow. An entry is (node, prop, driver, target). When the table is full the value snaps and
`Lost::motions` counts it.

### How it is drawn

- Offset: as today (`shift`), no renderer need.
- Opacity, scale, rotate, blur: the node is a **kept layer** (`PushLayer { keep: true, transform, opacity, filter }`),
  so a frame of motion composes a texture and draws nothing inside. Where the renderer has no kept layers (chips), a
  rule falls back by a table: `pop` → `fade`, `scale` → nothing, `slide` stays.
- Level: [ELEVATION.md](ELEVATION.md), `Rise`.
- Angle, uniform, colour: a paint value changed in place; the chunk keeps its geometry.

Damage for a transformed node is the bounding box of its ink rectangle under the transform, old and new.

### Exit

A node that leaves the view with an exit rule is kept in the tree, marked `leaving` (as `animate_out` does:
`is_leaving`), takes no input, and is removed when its motion ends. This is also the teardown hook the roadmap asks
for. A view that comes back while leaving turns around from where it is.

### Two axes and the hand-off

`Touch2` (velocity on both axes from the last 100 ms) and `Spring2` (two springs with one config) in `fusuma-anim`.
A drag ends with `Spring2::impulse(velocity)`, so what was thrown keeps its speed. `dnd` uses it for the dragged row.

### Optional, not in the phases

A soft body (wobble) needs a mesh-warped layer in `sumi`. Left out until asked for.

## Phases

1. **M1. Tokens** (3 days). Curves, springs and rules in the three system files; generator; `MotionSpec` in `Theme`;
   `dialog.rs` and `toast.rs` read their rule instead of their own constants. Gate: pictures unchanged with rules that
   restate today's motion.
2. **M2. Enter, exit, stagger in the view layer** (4 days). `.enter`, `.exit`, `.stagger`, `leaving` nodes; simulator
   tests that read a pixel at three times. Uses offset and opacity only, so it needs no renderer work.
3. **M3. The motion table and new props** (1 week, after R0). `Prop`, `Tree::motions`, `.scale`, `.rotate`; drawn through
   `Renderer::transform` and a layer; fallbacks by `Capabilities`.
4. **M4. Two axes** (3 days). `Touch2`, `Spring2`, `dnd` hand-off.
5. **M5. Kept layers** (after R4). Motion composes textures. Gate: a pop-in of a 300-node dialog draws its content once
   (counted).
6. **M6. Gallery** (2 days). A Motion page: every rule of the design in force, played on a button; a card to throw;
   the budget switch.

## Tests that must exist

- Every rule in every system names an existing curve or spring.
- `MotionBudget::Off`: every rule ends in one frame.
- A new target in mid-flight never jumps: position and velocity are continuous across it (as `springs.rs` tests).
- An exiting node takes no input and is gone when its motion ends; coming back turns it around.
- No allocation in a session that plays every rule.
- The motion table full: the value snaps and is counted.

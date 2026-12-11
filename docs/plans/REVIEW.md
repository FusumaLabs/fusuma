# Project review (2026-12-11)

From a CodeGraph pass (368 files, 14 835 symbols), a read of `tsubo`, the view layer, the renderers, the showcase and
`docs/ROADMAP.md`. Nothing was built or run for this review: numbers quoted are the roadmap's own. Two plans follow from it:
[ELEVATION.md](ELEVATION.md) and [SUMIE.md](SUMIE.md).

## Short answers

| Question | Answer |
|---|---|
| Do we have elevation? | A first form: 3 levels, 3 styles. Not Material's. See [ELEVATION.md](ELEVATION.md). |
| How good is `tsubo`? | Very good at what it does (integer, no allocation, incremental, checked against Taffy). Not a full CSS engine, and the toolkit does not lay out with it. |
| Do we surpass Iced and Xilem? | In reach (chip to web), incremental work and layout cost: yes, by our own numbers. In maturity, text, ergonomics on a desktop and proof by outside users: no. The claim cannot be published yet. |
| Is the API Elm with the Xilem twist, and better? | The shape is right and some parts are better than both. Six rough spots keep it from being better to write. Listed below. |
| Is the roadmap dated? | Partly. Five places are listed below. |

## Gaps, by weight

### 1. Nothing outside has used it

The roadmap says it itself: no outside app, no phone, no screen reader, 0.3.0 not released. Every claim below rests on our
own tests. This is the largest gap and no code closes it.

### 2. Text

- No right-to-left, no bidirectional text, no shaping on the integer renderer.
- The text field is wrong off the Latin range (caret on UTF-8 boundaries, the roadmap says).
- No selectable read-only text, no multi-line selection (the skill file says).
- No system fonts yet (Fontique is "to wire up").
- IME: not found in the code read. To check.

Iced and Xilem (through Parley and cosmic-text) are ahead here.

### 3. The renderer layer

- **Vello draws shadows as up to 12 stacked boxes** (`Renderer::draw_shadow` default). `fusuma-render-vello-common` overrides
  the gradient and not the shadow, though `vello_cpu` and `vello_gpu` 0.4 both have `fill_blurred_rounded_rect`. The integer
  renderer has a real one-pass soft shadow (`soft.rs`). So the microcontroller draws a better shadow than the GPU.
- No scale and no rotation in `Renderer` (roadmap). This blocks any motion beyond slides and fades.
- The GPU scene is recorded whole every frame; an image is copied at each draw (roadmap).
- Three renderers are held to one look by tests. Each new effect is written two or three times.
- `draw_wgsl` carries 4 integers; a pixshade shader needs 5 colours and a time (roadmap).

### 4. Two layout walks

`tsubo::tree` (1 463 lines) and `fusuma-ui/src/layout.rs` (4 239 lines) both lay out flex and grid. `walks_agree.rs` holds
them together and four known differences are filtered out. The roadmap gives reasons to keep two. The cost stays: every
layout feature is written twice, and `tsubo`'s benchmark numbers are not the toolkit's. A node is 224 bytes against an aim
of 128.

### 5. The view layer's rough spots

See "The API" below.

### 6. Benches fit to publish

`benches/layout-compare` is not built. The Iced table is from before the layout passes. The Taffy table is one run on a
busy machine, typed by hand. Until the script and `bench.json` exist, no "faster than" goes on the website.

### 7. Size of single files

`examples/gallery/src/lib.rs` (5 600 lines), `layout.rs` (4 239), `tree.rs` (3 655), `fusuma-render-integer/src/lib.rs`
(3 426), `reactive/components.rs` (2 184). `components.rs`, `more.rs` and `extra.rs` are named by when they were written,
not by what they hold.

## Quality signals

Good: no `todo!`, no `FIXME`, 6 `#[allow]` in all of `crates/*/src`, clippy clean, `unsafe` in few places, mutation checks,
five fuzz targets, oracles against Taffy, a component catalog the code is held to, design tokens as data.

To look at:

- 3 145 `unwrap()` and 355 `expect(` under `crates/*/src` (tests inside those files are counted). A count of the ones
  outside `#[cfg(test)]` is worth one script run.
- 27 `panic!` in sources. `Program::perform`'s default panics at run time: a missing method that the type system could catch
  (a second trait, `AsyncProgram`).
- Limits that drop work without a word in a release build: `TASK_CAP` 4, `SUB_CAP` 4, queue 16, 8 timers, 8 nested clip
  levels in `paint.rs`, 12 shadow layers, 8 grid columns.

## tsubo

**Strong.** Integer, `no_std`, no allocation, no recursion, no dependencies. Incremental with a dirty byte per node; a box
that only moved carries its subtree. Oracles against Taffy with seeds, a fuzz target that holds incremental equal to
scratch. Roadmap numbers against Taffy 0.15: 2.5x from scratch, 10x to 15x on small changes, 0 against 1 551 allocations.
For a microcontroller there is nothing like it in Rust.

**Weak.**

- Not CSS in full: at most 8 grid columns, no `minmax`, no line placement, no named lines, no wrapping column, no `order`,
  no insets beyond corner pins, `shrink` 0 by default (CSS: 1). Each is a surprise for someone who knows CSS.
- `Style` is one fat value (about 30 fields, `tracks: [Track; 8]` in every node) returned by value from `Nodes::style`.
  A split into a small hot part and a grid part would help the 128-byte aim.
- The oracle allows up to 2 px. Baselines, pins and `max_lines` have no oracle.
- The toolkit does not use `tsubo::tree`, so `tsubo` is proven by its tests, not by the gallery.
- Not published, no README of its own aimed at a user outside Fusuma.

**Verdict.** Best in class for its target. Not a replacement for Taffy for someone who wants CSS. Say "flexbox and a simple
grid in integers" and the claim holds.

## Against Iced and Xilem

| | Fusuma | Iced 0.14 | Xilem / Masonry |
|---|---|---|---|
| Runs without an allocator, on a chip | yes | no | no |
| Targets | chip, desktop, web, text UI, e-paper (phone untested) | desktop, web | desktop, web, Android (early) |
| After a message | view runs whole, tree is patched, layout and paint only where changed | view, layout and draw of everything | view diff, Masonry passes are incremental |
| Damage out of the diff | yes | by comparing primitives | partial |
| Messages | `Copy` values, a log that replays | values (`Clone`), time travel in 0.14 | closures that change state |
| Async | `Task::perform(id)` and a `perform` method | `Task::perform(future, f)` | `task`, `worker` views |
| Text | Latin, left to right | full (cosmic-text) | full (Parley) |
| Accessibility | AccessKit on desktop, never run with a reader | none shipped | AccessKit, used |
| Custom widgets | leaf only, no children | full | full |
| Transforms | none | yes | yes |
| Users, releases | none, unpublished | many | some |

So: **ahead** on reach, on allocation, on incremental layout and paint, on replay and on design as data. **Behind** on
text, custom containers, transforms, ergonomics on a desktop and on everything that only users prove. "Surpass" is true for
the embedded-to-web span, which neither of the two covers at all. It is not true for a desktop app today.

## The API

**What is right.** `init`, `update`, `view(&State, &Env)`, `subscription`: Elm. Views are typed values with tuples as
children, `lazy` and `memo`: Xilem. Handlers are values, not closures, so a session replays. `Component` with `Lift` nests
state with no closure and no allocation. `Env` carries size, scale, dark, text size and language. `Lost` counts what did
not fit. This is a coherent design and the "tree is the previous state" idea is simpler than Xilem's `prev` and view state.

**What is rough**, from `examples/showcase/src/lib.rs`:

1. **`Msg: Copy` leaks.** `Msg::Typed(u16, usize)` carries the length of a text because the text cannot ride in a message.
   Big answers go around `update` through an `Inbox`. `Effect::Toast` takes `&'static str`, so a toast cannot show a made
   text. In Elm the model is the one truth; here the text of a field lives in the tree. Proposal: a `Copy` inline string,
   `Str<N>`, in `fusuma` (`Msg::Typed(Str<48>)`), and on the `alloc` tier a `Msg: Clone` runner.
2. **Capacities are in the app's type**: `Runner<Showcase, 320, 64, 0>`. Three numbers a newcomer must guess. Proposal: an
   `alloc` runner that grows (`Runner<P>`), and the const form kept for chips.
3. **`Either4::First(..)`** for a `match`. Proposal: a `one_of!` macro that numbers the arms, and `AnyView` on `alloc`.
4. **`(text("x"),)`**: a one-tuple for one child. Proposal: `impl Children for V where V: View` (check it does not clash
   with the tuple impls; `ViewMarker` exists for this).
5. **`.width(Length::Fill(1)).height(Length::Fill(1))`** four times in one file. Proposal: `.fill()`, `.fill_width()`,
   `.fill_height()`.
6. **`Task::perform(LOADING)` plus `fn perform(state, id)`**: the work is named by a number and written elsewhere. It is
   the price of a `Copy` task. On `alloc`, `Task::future(fut)` as Iced has it.

Also: `lazy` keys are written by hand (a stale key shows a stale page; the debug check in the roadmap is the fix),
`Task::scroll_to_text` finds its place by matching a string, and a change of `Either` branch drops focus and scroll.

**Verdict.** Better than Iced in what it costs to run. Better than Xilem in that events are values. Not yet better than
either to write on a desktop. Items 1 to 5 are small and would change that.

## Where the roadmap is dated

- "Where it stands (2026-12-08)": 29 crates and 139 000 lines. Now 31 crates under `crates/` and about 136 000 lines there;
  the glass design and `nav_pane` came after.
- "Order of work" says the view layer is "in progress" while the gallery and showcase are both `Program`s.
- "Decisions" ends with "Fusuma is not published yet: no versions"; the release note says crates.io holds a partial 0.2.0.
- "Layout against Taffy": the text under the table speaks of 53 µs and 3.8 µs, the table says 36 and 2.9.
- The Elevation item says a lifted box "keeps room for what is under it". That is the limit [ELEVATION.md](ELEVATION.md)
  removes.
- The "Gradients and shadows" item reads as if Vello drew real shadows. It overrides only the gradient.
- At 216 KB the file is a log, not a roadmap. Proposal: keep "open" items and decisions in `ROADMAP.md`, move the done
  items with their evidence to `docs/HISTORY.md`.

## What to do, in order

1. Real shadows, in `sumie` ([SUMIE.md](SUMIE.md) S2 and S3); nothing more is built on Vello.
2. Elevation, phases 1 to 3 of [ELEVATION.md](ELEVATION.md).
3. The five small API items above.
4. `benches/layout-compare` and `bench.json`, so claims can be shown.
5. `sumie` ([SUMIE.md](SUMIE.md)): decided, first in the order of work.
6. Text: selection, then bidirectional text on desktop.
7. 0.3.0 and one outside app.

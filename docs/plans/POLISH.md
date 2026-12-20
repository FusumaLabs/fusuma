# Polish: the components and the Fusuma design

Asked 2026-12-17: the components do not look ready; the Fusuma design needs care: paddings and parts too big or out of
proportion, too many lines, "pseudo shadows". Audit of the gallery renders (`FUSUMA_SHOWCASE_PNG=<dir> cargo test
--release -p fusuma-gallery`, Fusuma design, dark and light, 1024x600):

- **Too big.** A control is 44 px (`size.control_height`, the touch minimum) on every host, so a desktop with a pointer gets
  56 px buttons, a 56 px filter field, 60 px sidebar rows for 15 px text, and 56 px square header buttons. There is no
  density: one number serves a thumb and a mouse.
- **Too many lines.** Panel in card in panel, each with its own 1 px outline; every secondary button, every field and every
  card outlined at once; scroll fades and a seal bar on top of that. The eye finds no rest.
- **Pseudo shadows.** `elevation_style = "sheets"` draws stacked hard-edged sheets under every raised card (the light cards
  have a hard line below them). It was a choice of the design; it reads as a bug.
- **Out of proportion.** Icon buttons and the collapse button are squares much bigger than their icon; padding differs from
  card to card (12, 18, 20 px); title and caption sizes (21, 15, 11) leave no step between body and caption.

## Rules (what "polished" means here; every package is checked against them)

1. One level of outline per area: a page holds panels by a change of surface colour, not by a line. In Fusuma, outlines are
   for text fields and focus; secondary buttons are quiet tonal surfaces. A box inside a box has no second line.
2. A shadow, or a sheet, only for what floats (dialog, menu, popover, toast), never for a card in the page. The default of
   the Fusuma design is `off` for cards.
3. Density is a theme setting, not a number in every widget: `Density::Comfortable` (touch: controls 44, rows 56) and
   `Density::Compact` (pointer: controls 32, rows 36, paddings one step less). A host picks it from its input (touch, phone,
   e-paper, embedded: comfortable; desktop and web with a pointer: compact), the user can override it in settings.
   The 44 px touch target stays where there is a finger.
4. Paddings come from the `space` tokens only (xs 2, sm 6, md 12, lg 20), and a panel has one padding for all its sides and
   the same gap between children; no widget has its own number.
5. An icon button is as large as its icon plus `space.sm` on each side, not a control-height square, unless it is in a row
   of controls.
6. Text steps: caption 12, body 14 (compact) or 15, title 20; a heading has more room above than below.

**Renderer cross-queue:** A9 (`a029060`) and A10b (`7d1c57f`) are complete in sumie; their cache and stroke
semantics, GPU fallback, tests and mutation evidence are recorded in [AUDIT.md](AUDIT.md). They do not tick a visual
polish package.

## Packages (a worker takes one at a time; the manager looks at the renders before ticking)

| | Package | Files | Done-check |
|---|---|---|---|
| [x] | **P1. Density** (`426ca94`, `c3839b1`). `Density {Comfortable, Compact}` on `Theme` (default Comfortable), a `with_density` builder, desktop/web and the gallery start Compact, settings key `density`. Controls, list and tab rows, fields and component padding follow the theme; specs and ROADMAP updated. | `crates/fusuma-ui/src/{theme,widgets,layout}.rs`, hosts, `design/systems/*.toml`, `scripts/design.nu` | Compact and Comfortable gallery renders inspected for Fusuma, Glass and Cyberdeck in both modes; release workspace tests, clippy, design checks and layout gate pass. |
| [x] | **P2. Lines** (`55de487`, `aa2c1e3`). Fusuma panels use surface steps; secondary and disabled buttons have no outline, idle fields have a quiet edge, and focus remains distinct. Glass and Cyberdeck keep their designs. | `crates/fusuma-ui/src/{fusuma,textinput,theme}.rs`, gallery | 48 Fusuma renders inspected; outline and focus regressions pass; Washi panel/page ≥1.1 and focus ≥3:1 in both modes. Release workspace, clippy, design check and layout gate pass. |
| [x] | **P3. Shadows** (`ca8c068`). Fusuma resolves requested Raised page cards to Flat for both layout and paint; floating sheets remain. Glass keeps its blur and Cyberdeck its look. | `design/systems/fusuma.toml`, `theme.rs`, `tree.rs`, layout, paint | dark/light Buttons, Controls, List and Components renders inspected; Glass/Cyberdeck Buttons and Components byte-identical to P1; tile margin, theme-switch and floating regressions pass (three resolver mutants killed); release workspace, clippy and layout gate pass. |
| [x] | **P4. Spacing** (`dcc7de6`, `26e501a`, `1e0dad6`, `219be9a`, `c5b5e5e`, `7153217`). Done for the gallery and shell: 12 px Fusuma panel padding and gap, type steps, matching tiles and token-sized OTP boxes. Library components see P5. | gallery `pages.rs`, design tokens, reactive OTP | 48 Fusuma renders inspected; panel, tile and OTP regressions pass; the annotated pixel guard rejects direct and local-bound mutants. Release workspace, clippy, design check and layout gate pass. |
| [x] | **P5. Theme-aware nested component sizing** (`e04f756`). The active theme reaches composed views; stat cards, their nested tags, alerts, banners, empty states and snackbars use spacing tokens, and OTP defaults to the theme's control size and small gap. A theme epoch revisits lazy/memo subtrees once on theme change. The gallery's featureless build and heading inset work; remaining legacy components are P7. | reactive component sizing and gallery | Theme/density/scale and cached-subtree regressions, explicit OTP overrides, both feature sets and no-std; featureless heading regression and whole-file literal debt guard. Render differences and gates below. |
| [ ] | **P6. Page by page.** One page at a time (Buttons, Controls, List, Navigation, Pickers, Data, Progress, Text, Components, Account, Climate, charts), each rendered in dark and light and in Compact and Comfortable, a list of what is still off, fixed, the render checked against the rules | the page and the widgets it shows | the worker's before/after pictures; the manager decides if it is ready |
| [ ] | **P7. Remaining composed-component dimensions.** Migrate or justify each of the 37 remaining exact legacy literal lines in `COMPONENT_LITERAL_DEBT`: accordion, segmented, breadcrumbs, pagination, steps, kbd, code_block, code_view, dismissible_alert, rating, page_dots, carousel, timeline, table, tile, select, combobox, tree_item and nav_row. Include nested rebuilds on theme and density switches; decide whether rule thickness and artwork dimensions need design tokens rather than spacing tokens. | `crates/fusuma/src/reactive/components.rs`, gallery pixel guard | Remove each guard allowance as it is migrated; mutation-checked theme/scale regressions and before/after renders in all designs. |

### P6 partial — select disclosure

The shared reactive select now uses its button's existing icon slot for a down chevron when closed and an up chevron when open. Previously it was visually indistinguishable from an ordinary button. The label remains the accessible name; the control and menu do not gain extra nodes. A regression checks both directions across rebuilds and the existing interaction test covers selecting and dismissing. The Material 3 gallery render test now includes Pickers. Before/after renders are in `/tmp/sumie/polish-before` and `/tmp/sumie/polish-after`; inspected Fusuma dark, Glass dark, Cyberdeck light, Material 3 light and the small-phone Pickers. This is a narrow P6 slice, **not** completion of P6 or P7: all four designs, both densities, both modes, narrow states, focus/hover, contrast, other component families and performance still need the planned full audit.

### P6 partial — Components gallery mascot

Removed the extra, unlabelled standalone crab preceding the two labelled tiles on the Components page. It consumed horizontal room and forced the second tile onto a separate row in Glass and Cyberdeck. The mascot in its labelled tile remains. Cyberdeck light regression renders a fixed region that contained 402 primary-coloured pixels before the change and none after. Before/after screenshots in `/tmp/sumie/polish-before` and `/tmp/sumie/polish-crab-after` were inspected for Glass light and Cyberdeck light; the tiles now sit side by side. This changes the gallery composition, not the tile implementation; P6 remains open.

### P6 partial — Cyberdeck selected hatch

The chosen row and tab retain the diagonal Cyberdeck hatch, but the accent is now mixed 30% rather than 62% over the surface. The shared hook already determines the hatch colour, so this adds no paint or layout operations. A regression checks text-to-hatch contrast of at least 7:1 and hatch-to-surface contrast of at least 1.1:1 across all seven Cyberdeck palettes in dark and light; the original mix failed at 6.53:1 for the default palette. The generated design spec was updated. Inspected before/after Components screenshots in `/tmp/sumie/polish-crab-after` and `/tmp/sumie/polish-hatch-after` in both Cyberdeck modes. The stripes remain visible, while the labels are easier to read; real display and screen-reader checks remain open. The old mix was a manual mutant caught by the regression; the one automatic whole-function mutant was unviable (`Color` has no `Default`).

### P6 partial — tonal-button state contrast

The primary, secondary and ghost hierarchy in the Fusuma Buttons baseline is intentional; the adjacent shared tonal action instead had accent-colored text and icon on an accent-tinted fill. In Washi this measured 3.69:1 dark / 3.72:1 light idle, falling to 2.68:1 / 2.70:1 pressed. The shared `tinted_button` tonal ink now uses the existing normal text color, while its tinted fills, hover/pressed transitions, geometry, disabled look, primary/secondary/ghost and palette tokens stay unchanged. Washi contrast becomes 10.76:1 / 10.95:1 idle and 7.83:1 / 7.94:1 pressed. Material 3 uses its own role-based button hook and is unchanged.

A failing-first style regression checks all 29 registered palettes, dark/light, idle/hovered/pressed and 101 sampled hover blends, across the default, Fusuma, Cyberdeck and Glass hooks: ≥4.5:1 for text and its opaque fill (minimum endpoint 4.87:1). A separate regression exercises icon/label fit, pointer hover/press/activation, visible keyboard focus and activation, disabled pointer rejection, stable node identity, zero allocations on unchanged themed sync and no idle repaint across all four designs and both modes/densities. Widths are 120/160 px with linked fonts and 160/200 px without default features, whose bitmap face is wider. Disabled contrast is not claimed; custom palette colors and physical-display contrast are not covered.

Inspected Fusuma Buttons 1024 px dark/light × compact/comfortable before/after (`/tmp/sumie/tonal-before` → `/tmp/sumie/tonal-after`), and the shared icon button at 180 px in the four corresponding mode/density combinations (`/tmp/sumie/tonal-narrow-icons`). The 360 px gallery deliberately omits tonal buttons, so it is not evidence for the changed control. Inspected Cyberdeck, Glass and Material 3 dark desktop; Cyberdeck's chamfers and Glass's pills/frost remain, and the Material 3 before/after image is byte-identical. This does not close the overall button/state audit.

### P6 partial — form-field label hierarchy

The shared form-field label and optional helper were both small muted captions, so the control's name had no visual priority over supporting text in Fusuma's Text and Bars pages. `form_field` now uses the existing body text role for the label; helper and error remain captions, and the control, surfaces, spacing and tree shape are unchanged. This adds no theme-dependent reconstruction or node. The larger label increases the component's height and may truncate sooner for unusually long labels or tighter parents; it does not add wrapping or programmatic label-to-control association.

A failing-first regression checks actual body-role ink against a separately rendered reference, caption hint sizing, bounds and ordering at 140/240 px and 150% scaling at 240 px, both densities and all four designs in both modes. It checks pointer hover and focus, keyboard focus, disabled pointer rejection after update, hint-to-error, stable IDs, zero allocations on unchanged sync and no idle repaint. Opaque token-color contrast for body text on background/surface/raised is ≥10.64:1 across all 29 palettes and both modes (Washi raised: 12.90:1 dark, 12.35:1 light). These token calculations do not establish contrast over arbitrary custom or translucent Glass backdrops; no screen-reader or physical-device pass was performed.

Inspected eight Fusuma before/after combinations: 1024 px Text and 360 px Bars, each dark/light × compact/comfortable (`/tmp/sumie/field-label-before` → `/tmp/sumie/field-label-after`); Text omits the composed field in the phone layout, so the Bars form is the phone evidence. Cyberdeck, Glass and Material 3 dark Text were visually spot-checked; the Glass frosted presentation and sibling shapes remain. Existing phone toolbar clipping is outside this label slice. P7 spacing literals in this component remain unchanged.

### P6 partial — stat-card change hierarchy

The shared stat card's saturated solid change tag was more prominent than its metric in the Fusuma Components, Data and Account pages. Its existing rounded, caption-sized tag now uses the theme's `ToneSoft` surface and muted caption ink; the card, metric, spacing, shape and standalone `tag` are unchanged. This replaces the existing nested themed tag with the same row/label nodes inside the already-themed card: no additional node, decoration, or themed rebuild layer.

The focused regression exercises all four tones and their transitions, all four designs, both densities and constrained 140/240 px parents; it checks text ordering and fit, caption sizing, token padding, rendered fill, stable identity, zero allocations on unchanged themed sync and no idle repaint. It also checks caption-on-soft contrast for all 29 registered palettes, dark and light, all tones: the minimum is 4.515:1 (Washi dark warning); Washi success is 4.622:1 dark and 4.836:1 light. These are opaque token-color WCAG calculations, not a screen-reader or physical-display assessment; arbitrary custom colors are not covered. The tag is informational and has no interaction states. Text without a sign or other wording can still rely on color to communicate direction, and very long stat text remains single-line.

Personally inspected 1024 px Fusuma Components and Data dark/comfortable before/after, and Account before/after in both modes and densities (`/tmp/sumie/cards-before` → `/tmp/sumie/cards-after`); the stat is visible in each desktop Account image. The gallery omits the stat on its 360 px lite pages, so the four corresponding dark/light × density narrow comparisons were inspected on the actual shared stat card in a 200 px-wide rendered fixture (`/tmp/sumie/cards-narrow`), not represented as phone gallery coverage. Glass and Cyberdeck dark Account before/after were inspected; their card shapes and the Glass frosted backdrop remain. Other siblings and modes were geometry/color tested, not visually audited here. No P7 literal was removed.

### P6 partial — dismissible alert action

The shared dismissible alert used a small `x` button with an ambiguous accessible name: in Fusuma the measured target was 24×32 px compact and below 44 px wide comfortable. It now says `Dismiss`, retains the existing secondary look and action message, and measures 58×32 px compact and 70×44 px comfortable in the bitmap measurement fixture. At narrow widths the text column and action wrap instead of squeezing the title or action. The component adds one layout-only spacer node and no decorative paint; it does not change spacing tokens or P7 literals.

A failing-first regression checks the action name, title/body/button bounds, click message, hover, keyboard focus, disabled input, node identity, zero allocations and no idle paint across the four designs, both densities and actual 160/200/300 px parents, including the no-default-features build. It deliberately catches a simpler label-only or fill-width approach that clips the title in narrow Material 3. Material 3's existing comfortable button height in this fixture is 40 px; this slice does not claim a 44/48 px Material target. Very long alert copy is still single-line and may clip under extreme constraints.

A temporary release microfixture compared the original alert against the wrapped alert, alternating six 300,000-iteration runs of unchanged themed sync + tree update + no-op paint. Old: 93.5–97.5 ns/iteration; new: 102.6–105.8 ns/iteration (paired ratios 1.062–1.105, about 6–12 ns). This is an investigated microbenchmark delta from an extra node, **not application frame time**; the fill-width alternative avoided that node but failed narrow-label geometry. No app-level timing was measured.

Personally inspected Fusuma dark/light × compact/comfortable, 1024 px and 360 px before/after (`/tmp/sumie/alert-before` → `/tmp/sumie/alert-after`); the final wrapped version is byte-identical to those after captures at these widths (`/tmp/sumie/alert-wrap-after`). Inspected Glass/Cyberdeck dark before/after (`/tmp/sumie/polish-sidebar-after` → `/tmp/sumie/alert-siblings`); their shaped buttons and frosted surfaces remain. This is a bounded action fix, not a complete overlay audit.

### P6 partial — form helper hierarchy

The shared `form_field` painted ordinary hint text inside a `Surface::Surface` strip, making it look like a second input in Fusuma and producing an outlined-looking box inside Glass and Cyberdeck cards. An ordinary hint is now transparent and inherits its parent; the error still uses the existing danger-soft background. The retained row, text role, padding, geometry and colors do not change, and the hint no longer adds a surface paint. An error-to-hint transition retains the same row/node and geometry.

A failing-first pixel regression covers Fusuma dark/light, compact/comfortable, 140/240 px parent widths, unchanged sync (zero allocations, same node, no repaint), visible control hover/focus/disabled borders, a 44 px comfortable control, a fitting short hint, and the error tint. Token-based sRGB contrast for muted text on the Fusuma raised surface is 6.01:1 dark / 5.45:1 light, and on danger-soft is 5.79:1 / 4.90:1. Hints inherit their actual parent background; contrast against arbitrary custom backdrops is not guaranteed by this change. Long hint wrapping is also not addressed.

Personally inspected before/after screenshots in `/tmp/sumie/form-before` and `/tmp/sumie/form-after`: Fusuma dark/light, compact/comfortable at 1024 px and 360 px, plus dark and light error examples. All eight error-state image pairs were byte-identical. Inspected Glass and Cyberdeck dark Text before/after (`/tmp/sumie/polish-sidebar-after` → `/tmp/sumie/form-siblings`); both lose the stray hint box while retaining their field shapes. This is one verified slice, not completion of field or P6/P7 audits.

### P6 partial — list and navigation label gutter

Fusuma's selected list row uses a 4 px accent bar. In compact density the label previously started 6 px from the row edge, leaving only 2 px between the bar and its label. Shared non-segment list-item measurement and paint now reserve the existing bar width before the ordinary leading padding for all rows, whether selected or not. This keeps their labels and optional icons aligned, uses 6 px between the bar and content in compact density, and accounts for the gutter when fitting an ellipsis. It adds no paint operations or theme token. Designs without a bar and cell/segment rows keep their prior geometry. Comfortable row height remains 44 px.

A failing-first regression checks the actual drawn text origin and natural row width with/without a bar, both selected states, icon and no icon, and both densities. A 36–100 px narrow-row sweep checks fitted text bounds and the selected, hovered, disabled and keyboard-focus states, including a visible focus-outline pixel. An unchanged reactive sync keeps its node, allocates nothing and paints no frame. From palette tokens, Fusuma text / selected raised surface contrast is 12.36:1 dark and 15.30:1 light; the accent bar / selected surface is 5.65:1 and 4.63:1. Colors are unchanged.

Personally inspected List before/after for Fusuma dark/light, compact/comfortable, 1024 px and 360 px (`/tmp/sumie/list-before` and `/tmp/sumie/list-after`). The label now has visible breathing room and the rows stay aligned. Inspected Glass, Cyberdeck and Material 3 dark compact List spot checks (`/tmp/sumie/list-siblings`); their PNGs are byte-identical to their prior captures. This is not a full state, device or component-family audit.

### P6 partial — Material switch rows

Material 3's 32 px track filled a 32 px compact switch row, so stacked tracks touched. Shared switch measurement now uses the existing 36 px compact row token, leaving 4 px between tracks, and the scaled 48 px Material touch-target token in comfortable density instead of the 40 px control height. At 2x those rows measure 72 and 96 px; the track geometry, colours, other controls and non-Material switch sizing are unchanged. Intrinsic row bounds and padding-hit tests cover both densities and scales; constrained parents can still force a smaller target. An unchanged reactive switch sync allocates nothing, preserves its node and causes no paint. The existing Material role-pair contrast tests pass; WCAG sRGB calculations from palette tokens give label / raised surface 11.08:1 dark and 13.94:1 light, and on-primary thumb / primary track 7.71:1 dark and 6.44:1 light. No colour or hierarchy token changes here.

Inspected compact Material dark and Fusuma dark before/after (`/tmp/sumie/polish-sidebar-after` → `/tmp/sumie/switch-after-compact`) and comfortable Material dark and Fusuma dark (`/tmp/sumie/switch-before-comfort` → `/tmp/sumie/switch-after-comfort`). Compact Material tracks are separated and labels stay centered; the two Fusuma Controls PNG pairs are byte-identical. Light, interactive states and narrow layouts were not manually inspected in this slice. This is a bounded switch fix, not completion of the button/field or state audit.

### P6 partial — sidebar scroll cue

The gallery sidebar uses the existing persistent scrollbar cue without the edge fade. The fade was drawn over partially visible navigation text, making the words appear washed out; the bar continues to show that more entries exist. A regression renders Components, switches the sidebar to the explicit bar-only cue and checks that every sidebar pixel is unchanged. With the previous combined cue it fails. Inspected Glass light and Cyberdeck light before/after in `/tmp/sumie/polish-hatch-after` and `/tmp/sumie/polish-sidebar-after`; the visible `Who and what` label is clear. A scroll viewport can still clip a row at arbitrary scroll positions; this change does not claim whole-row snapping. This uses the existing cue and removes fade paint; it does not change all scrollers or add paint work.

### P7 partial — select menu spacing

The select menu uses the active theme's small inset and extra-small row gap, including after a theme change; its former hard-coded inset/gap entry was removed from the exact literal-debt guard. The layout regression checks the actual menu and row rectangles with two distinct theme spacings. An unchanged-theme regression also verifies zero allocations, stable node IDs and no repainted frame on the selected open-menu path. The open-menu pictures `/tmp/sumie/select-menu-before.png` and `/tmp/sumie/select-menu-after.png` were rendered and inspected. For 16 alternating process pairs, each running 20,000 unchanged select sync + update + no-op paint iterations, median process mean was 100.5 → 105.5 ns/iteration; median paired ratio 1.056. A second 24-pair run gave 101 → 106.5 ns (ratio 1.060). This is a small but repeatable ~5–6 ns microbenchmark cost of checking theme-derived menu style on rebuild, under shared machine load; it is not an application-frame or active-paint benchmark. No unrelated rendering or solver change was made. P7 remains open for the other 37 entries.

### P2 audit — Buttons, Fusuma dark, 1024×600

Structural vertical strokes at rest, from `p1shots/fusuma-dark-Buttons.png` (coordinates are pixels from the left;
separate strokes at the same x on different cards are counted separately). Controls' outlines and the selected-row seal
are listed separately: they convey interaction rather than panel boundaries.

| Element | Before x | Before strokes | After strokes |
| --- | --- | ---: | ---: |
| Sidebar outline | 32, 271 | 2 | 0 |
| Sidebar scrollbar thumb | 262–265 | 1 | 1 |
| Splitter line / central grip | 277 / 274–278 | 1 | 0 at rest; thin accent on hover or drag |
| Content panel outline | 282, 991 | 2 | 0 |
| Variants card outline | 292, 628 | 2 | 0 |
| With an icon card outline | 645, 981 | 2 | 0 |
| Groups card outline | 292, 628 | 2 | 0 |
| **Structural total** | | **12** | **1** |

At this audit the filter outline (x 36, 267), button outlines and chosen-row seal (x 56–59) remained as interactive
marks. Subsequent P2 work makes Fusuma secondary and disabled buttons unoutlined and quiets the idle text-field edge;
focus remains distinct. Panel edges remain surface steps. The four Glass and Cyberdeck Buttons PNGs were unchanged against
`p1shots` at this audit; later G1/P4 differences are described below. The unrounded Washi surface/page contrast was only
1.066 dark and 1.081 light despite the spec rounding both to 1.1; the updated surface gives 1.115 dark and 1.111 light.

**KNOWN: theme-switch paragraph layout.** With the P4 gallery token-size changes, render Buttons, switch from Fusuma to
Cyberdeck, then go to Controls and back to Buttons: the description paragraph's rectangle changes from 306 to 320 px wide
(at x 296, y 238, height 51). Cyberdeck Buttons differs from the `b0857de` baseline in paragraph wrapping and the cards
below it. `Tree::invalidate` requests full remeasurement but the full-layout reset clears `Flow::wrap_w` only, not the
paragraph's cached width; investigate this before treating a switch as equivalent to a fresh build. The baseline regression
build timed out, so whether the defect predates P4 is not yet established. Glass also differs from that baseline because G1
is changing its backdrop and frost.

**P4 gallery inspection.** `p2shots-{compact,comfortable}`: all twelve requested pages inspected in dark and light.
The shared boxed cards have 12 px inset, child gap and gutter in Fusuma; the Components tiles now share a surface and a row.
The type data was changed to 12 px captions and 20 px titles (15 px body in both densities). At P4 the Fusuma gallery passed
its control-height and gap tokens to OTP boxes; P5 replaces that opt-in with theme-aware defaults. The pixel-literal guard
requires a reason on intentionally fixed demo dimensions; direct and local-bound mutants were rejected. The Data page extends below the viewport
because its chart demonstrations stack vertically; the page scrolls.

**Resolved in P5:** `cargo check -p fusuma-gallery --no-default-features` passes after gating four box-model-only calls;
featureless headings add their top inset with a spacer. Without box-model the watch sample is not max-width constrained
or auto-centred, and grid cards omit the self-alignment override.

**P5 render and test evidence.** Components, Account, Pickers and Data were inspected in both modes and densities for
Fusuma, Cyberdeck and Glass, against renders before `e04f756`. Cyberdeck and Glass each changed 16 compact PNGs and 12
comfortable PNGs; the other 46/50 Cyberdeck and 48/52 Glass PNGs respectively were byte-identical. Differences are the
new stat-card, tag, alert, banner and snackbar token spacing and, in compact Pickers, OTP control-size boxes; taller
content shifts charts and other following content down. Comfortable pages can scroll below the viewport. The full-file
guard records the 38 remaining literal lines explicitly in P7; changing an allowed accordion gap was rejected. Six manual
epoch/heading mutants were caught. `cargo test --release --workspace`, quality gate and layout gate (Node 224) passed
after rebase. No browser, hardware or screen-reader pass was run.

## Glass and Material 3 (asked 2026-12-17)

Before G1, Glass was a gradient with tinted panels: `blur_backdrop` existed, but there was no scene behind the panels,
edge light, saturation or depth. Material 3 now has baseline palette roles; its design hooks remain future work. Both designs
are measured by the rules above.

| | Package | Files | Done-check |
|---|---|---|---|
| [x] | **G1. Real frosted glass** (`b0857de`, `6bbce95`, `ce6ca35`, `1e0dad6`, `219be9a`, `c4868c8`). (a) A scene behind the Glass pages (soft colour blobs or a photo that moves with the page; a `Backdrop` the host or the gallery sets, typed, none by default). (b) A glass panel is: backdrop blur, a tint that keeps the text contrast over any scene (a floor on the tint, checked against a bright and a dark scene), a saturation lift of what is behind, a 1 px light edge brighter on the top and left than on the bottom and right, and a faint inner glow. All as `[decor]` data (`frost_blur`, `frost_tint`, new `frost_saturation`, `edge_light`), typed in code. (c) Full frames at 1024×600, CPU / Metal GPU ms (under concurrent load): Buttons dark 26.05 / 15.42, light 26.47 / 18.87; Components dark 48.67 / 20.40, light 31.14 / 20.53. Idle frames retain the final picture; damaged panes reblur (no separate pane cache). | `crates/fusuma-ui/src/{decor,paint,fusuma}.rs`, `design/systems/glass.toml`, gallery, sumie only if a pass is missing (saturation) | renders over a bright and a dark scene; contrast of body text over the frost at least 4.5; GPU equals CPU bit for any new pass; timings in the report |
| [ ] (deferred to 0.4) | **G2. Glass lens (optional, GPU first).** The iOS-style lens at a control's edge (a small refraction of what is behind, as a `Shader::wgsl` with the CPU Rust twin), for the chosen tab, the switch thumb and the slider thumb only | `crates/fusuma-render/src/shader_*.rs`, glass hooks | bit-exact CPU and GPU; off by default; a cost number | Scope check (0.3.0): not a `Shader::wgsl` job (shaders get no backdrop pixels); it needs a backdrop lens filter beside the G1 passes, with distinct source and output bounds, damage expansion and CPU/GPU sampling parity, est. 700-900 changed lines. Baseline at 1024x600: Buttons 17.04/6.45 ms CPU/GPU, Components 21.18/9.66 ms.
**G1 evidence.** At 1024×600 on an M-series Mac, ten full frames in a row (CPU / Metal GPU, ms):
Buttons dark 26.05 / 15.42, light 26.47 / 18.87; Components dark 48.67 / 20.40, light 31.14 / 20.53. This run
had concurrent CPU-heavy mutation testing; an earlier run was 19.90–24.60 CPU / 6.83–10.74 GPU, so the numbers are noisy.
CPU/GPU pictures are identical in all four cases. Body text and active control ink over black and white underneath the frost reach
at least 9.000:1 and 3.087:1 respectively. Nine manual mutants (floor, saturation, blur, scene opt-in, damage growth,
edge direction, inner glow, ordinary-card frost and the replacement-capability guard) were killed by the regressions. The
232/255 floor keeps that contrast, at the cost of a subtle backdrop through
nested cards. No separate per-pane blur cache: it would need invalidation by the actual scene and overlapping ancestors;
the retained final frame is reused while idle, and a damaged pane is reblurred. Buttons, Controls, Components and Navigation
were inspected in dark and light; the outer edge/glow shows in dark, the light panels are quieter and Components scrolls
below the viewport. An isolated worktree with the pre-G1 frost/damage/scroll policies and the same settled P4 gallery
produced byte-identical PNGs for every Fusuma page (64/64) and Cyberdeck page (62/62), in both modes. `cargo fmt --all`,
`cargo clippy --workspace --all-targets -- -D warnings`, GPU-feature clippy, `cargo test --release --workspace -- --test-threads 1`,
`just layout-gate` (Node 224, `GATE DONE`), `nu scripts/design.nu check`, and the 42 Metal GPU tests passed. No browser,
mobile hardware or screen-reader pass was run.

**Sources for Material 3** (read these before any M package; nothing is rebuilt from memory):
- The spec: https://m3.material.io (JS-rendered; dodai-ui keeps text snapshots of the pages it follows, so read those first).
- dodai-ui, `/Users/EBEMXC4/Projects/dodai-tech/dodai-ui`: `docs/designs/material.md` (the look: 1 px border, 12 px radius, 40 px
  controls, themes Material, Amber, Forest, Ocean, Rose, pastels, each light and dark), `dist/design/material/*.tokens.json`
  (DTCG tokens, one per theme: take the colours from there), `dist/design/spec/material.md` (2953 lines, the component spec
  with every state), `docs/M3_COVERAGE.md` (what is done there, and the gaps: analogue time dial, variable-thickness
  progress), `docs/m3/refs.toml` and `docs/m3/snapshots/*.txt` (the M3 pages we follow, as text), `dist/design/components.json`
  (the shared catalog), `crates/dodai-core` feature `material`, `crates/dodai-gpui` for how each component is drawn.
- Rule: read, do not depend. Fusuma takes the numbers and the rules into its own TOML and hooks (no dodai crate in the
  dependency tree, like pixshade). Where dodai-ui and m3.material.io disagree, m3.material.io wins and the report says so.
- The Expressive items (button sizes XS to XL, shape toggle, wavy progress, loading indicator morph, floating and vibrant
  toolbars) come after the baseline; M3 lists which.

| [x] | **M0. Read and map** (`9311172`). One document `docs/plans/MATERIAL3.md`: every M3 component against what Fusuma has (a table like dodai's `M3_COVERAGE.md`: have, partly, missing), the token map (M3 role to Fusuma role and the extra DESIGN.md roles; list the roles Fusuma lacks), the numbers that differ from dodai (shape scale, state-layer opacities, heights), and the order of M1 to M3 with sizes. No code | `docs/plans/MATERIAL3.md` | the table covers every component on the m3.material.io components list; each row names the Fusuma widget or "new" |
| [x] | **M1. Material 3 palette** (`b0857de`, `6bbce95`, `c6301de`). `design/systems/material3.toml` and a palette: the baseline scheme (seed 6750A4) light and dark, converted from dodai's `material-dark` and the light token files, with the M3 roles (`primary`, `on-primary`, `primary-container`, `on-primary-container`, `secondary-*`, `tertiary-*`, `surface`, `surface-container-lowest` to `-highest`, `outline`, `outline-variant`, `error`), mapped to the 16 Fusuma roles plus the extra roles of DESIGN.md. A seed colour to a scheme (the HCT tonal palette) comes after, as M4 | `design/tokens`, `scripts/design.nu`, `crates/fusuma-ui/src/palette*.rs` | the contrast table of the spec passes for every role pair M3 states |
| [x] | **M2. Material 3 baseline theme** (`8949ee5`). Selectable Material design; generated 0/4/8/12/16/28/full shape, 40 px comfortable buttons with a separate 48 px hit target, 56 px fields, selection/switch sizes, 8/10/10/16% state layers, and independent surface/elevation tokens. Inter's existing three roles approximate line heights; the 15 reference tuples are not painted (M2b). Remaining specialised components are M3. | `design/systems/material3.toml`, `crates/fusuma-ui`, gallery | 16 Material page/mode/density renders inspected; existing designs unchanged except approved Home count; mutation and gate evidence below. |
| [ ] | **M2b. Full typography metrics (0.4).** Implement independent glyph size and line height, weight 500 (Roboto Medium or equivalent), and tracking in rendering and measurement. The 15 M3 tuples in `reference_type_scale` are reference-only and not painted; M2 uses the nearest supported Inter Regular/Bold line-height roles. | renderer and text engine | metrics and shaping regressions for all roles; unchanged non-M3 renders |
| [ ] | **M3. Material 3 components.** Switch with a thumb icon, checkbox, radio, chips (assist, filter, input, suggestion), text field (filled and outlined, with a floating label), navigation bar, rail, drawer, top app bar (small, medium, large), FAB and extended FAB, segmented button, dialog, bottom sheet, snackbar, search bar | `crates/fusuma/src/reactive/`, `crates/fusuma-ui/src/` | each in the gallery in the new design, dark and light |
| [ ] | **M4. Dynamic colour.** A seed colour to a full scheme (HCT), `Palette::material(seed, dark)`; the gallery gets a seed picker | `crates/fusuma-ui/src/palette*.rs` | the same scheme as Google's reference for ten seeds |

**M2 evidence.** Official [shape](https://m3.material.io/styles/shape/corner-radius-scale), [states](https://m3.material.io/foundations/interaction/states/state-layers), [buttons](https://m3.material.io/components/buttons/specs), and [elevation](https://m3.material.io/styles/elevation/tokens) source data confirms the baseline and deprecates surface tint. Dark and light Buttons, Controls, List and Navigation were inspected in Compact and Comfortable. Of each density's old-design renders, Fusuma 62/64, Cyberdeck 60/62 and Glass 62/64 are byte-identical; only the approved Home count changes from 3 to 4. The changed-line `fusuma-ui` mutation run tested 114: 98 caught, 14 unviable, one timeout (a non-terminating index mutation), and one equivalent survivor (`m3_px` `>` → `>=` at `u32::MAX` returns the same maximum). Release workspace, fmt, clippy, design check, quality gate and layout gate (Node 224) passed. No browser, hardware or screen-reader pass was run.

Current M3 elevation supersedes the earlier tint proposal: [official elevation spec](https://m3.material.io/styles/elevation/tokens) says surface tint is deprecated and surface-container roles are not tied to elevation. Fusuma's public `Elevation::{Flat,Raised,Lifted}` map to M3 levels 0/1/3; component roles remain independent. Shadow blur/offset/alpha are Fusuma approximations, not prescribed by M3; the official table names dialog level 3 and menu level 2 but not snackbar, whose level 3 is a Fusuma choice.

Order: after P1 and P3 (density and flat cards first, they change what the new designs build on), then G1, M1, M2, M3, then G2 and M4.

Order: P1 first (everything else is measured in the new density), then P3 (the cheapest), P2, P4, P5, P6.
Cyberdeck and Glass are checked against the rules but keep their own looks; any change to them is named in the report.

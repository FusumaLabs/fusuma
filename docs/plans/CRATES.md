# Crates: fewer, and a clean first release (plan, 2026-12-11)

Read [README.md](README.md) first.

The workspace has 32 crates. Several are small and have one user or none. Nothing is released for real, so crates can
be merged, renamed and removed freely now; after the first full release they cannot.

## What is on crates.io (checked 2026-12-11)

A partial 0.2.0 from 2026-11-22, owner `sorinirimies`: `fusuma-render`, `fusuma-anim`, `fusuma-render-vello`,
`fusuma-render-vello-cpu`, `fusuma-render-vello-common`. Nothing else (`fusuma`, `fusuma-ui`, `tsubo`, `sumie`,
`fusuma-access`, `fusuma-platform-desktop` are not there).

A yank hides a version from new builds; it does not free the name or delete the code. So the five names stay ours,
and a removed crate's name is simply never used again.

## Decisions

- **Stay as their own crates**: `fusuma`, `fusuma-ui`, `fusuma-render`, `fusuma-anim`, `tsubo`, `sumie`,
  `fusuma-platform`, `fusuma-platform-desktop`, `-web`, `-embedded`, `-esp`, `fusuma-icons`, `fusuma-fonts`,
  `fusuma-cells`, `fusuma-charts`, `fusuma-vector`, `fusuma-access`, `fusuma-test`, `fusuma-doctor`.
- **`fusuma-palette` and `fusuma-avatars` stay**: they are Fusuma's own theming colours and avatar branding.
- **A platform is chosen by the target, not by a feature or a crate** (the rule of [SUMIE.md](SUMIE.md)).
- **No time is spent keeping the 0.2.0 crates compatible.**

## Organisation

### When something is a crate

Only for one of these reasons; otherwise it is a module or a feature of a crate that exists:

1. it is useful without the rest of Fusuma (an engine, a data set);
2. it has its own targets or a heavy dependency others must not get (a host, Parley, `wgpu`);
3. it is a program (a tool, an example).

### The layers

A crate depends only on layers above its own in this table. The directory stays flat (`crates/*`): the names group.

| Layer | Crates | Depends on |
|---|---|---|
| **Engines** (own names, usable alone, `no_std`) | `tsubo` layout, `sumie` drawing, `fusuma-anim` motion | nothing of Fusuma, except `sumie` on the contract |
| **Contract** | `fusuma-render`: the `Renderer` trait, its types, the conformance suite | geometry only |
| **Data** | `fusuma-icons`, `fusuma-fonts`, `fusuma-palette`, `fusuma-avatars` | contract |
| **Toolkit** | `fusuma-ui` (tree, widgets, themes), `fusuma-cells` (text UI, with console and panel) | engines, contract, data |
| **Parts** | `fusuma-charts`, `fusuma-vector`, `fusuma-access` | toolkit |
| **Facade** | `fusuma`: the view layer, and the one crate an app names | all above |
| **Hosts** | `fusuma-platform` (choice and settings), `-desktop`, `-web`, `-embedded`, `-esp`, text host | facade |
| **Tools** | `fusuma-test`, `fusuma-doctor` (moves to `tools/`: it is a program) | facade |

About 23 crates. An app names `fusuma` and one host; nothing else.

**Fusuma has a shader mechanism, not shaders.** `sumie` owns the mechanism: the `Shader` trait, the uniform block,
`Paint::Shader`, `Filter::Shader`, the screen shader. It does not depend on `pixshade`, and nothing in this workspace
does.

`fusuma-pixshade` (three widgets over `fusuma-ui`, a theme-to-palette mapping and the `pixshade` dependency) is gone
(2026-12-16): there is no adapter on either side. pixshade is a shader library that knows nothing of Fusuma; an app
that wants both writes the few lines of glue itself (a `Shader` is one function, `Shader::wgsl` and `Shader::kernel`
give the GPU side). Fusuma's own effects are `Fx` and `ShaderBox`.

### What breaks the layers today (checked in the manifests, dev-dependencies included)

- `fusuma-render` depends on `tsubo`, and `sumie` on `fusuma-render`, `fusuma-fonts`, `fusuma-icons`: so `sumie` cannot
  be used alone. To do: find what `fusuma-render` takes from `tsubo` (likely geometry); the atlas types
  (`fusuma-atlas`) go into `sumie`, so fonts and icons depend on the engine's format and not the engine on them.
- `fusuma-ui`, `fusuma-charts`, `fusuma-vector`, `fusuma-access`, `fusuma-test` name `fusuma-render-vello-cpu` or
  `fusuma-render-integer` (mostly for tests): each becomes `sumie` at SUMIE S2 to S4.
- `fusuma-platform-embedded` depends on the gallery example: a library must not; that part moves to the example or a
  test.
- `fusuma-palette` depends on `fusuma-ui`: data depending on the toolkit. Turn it round (see C4) or call it a part.

### `fusuma-render` goes into `sumie` (after SUMIE S4)

The trait stays, the crate does not. Checked 2026-12-11: once Vello is gone the only real implementation of `Renderer`
is `sumie`; the others are test doubles in `fusuma-ui` (`Spy`, `Said`, `NoAlpha`, `Counting`) and one in `sumie`.
And `sumie` takes its whole vocabulary (colours, shapes, paints, paths, images, effects) from `fusuma-render`, so the
engine cannot be used alone while those live in a crate named for the toolkit.

- `sumie` holds the types, the `Renderer` trait, the effects and the conformance suite (the suite behind a feature,
  as now). The CPU and the GPU renderer are two types that implement the trait; the toolkit, the text UI and tests
  stay generic over it.
- `fusuma::render` in the facade re-exports `sumie`, so an app's paths do not change.
- Geometry stays `tsubo::geometry`, re-exported by `sumie` as `fusuma-render` does now: one `Rect` from layout to
  pixels, no conversion. So `sumie` depends on `tsubo` for that module only.
- Not before S4: until then the Vello crates implement the trait too, and moving it twice is waste.

The Contract layer then disappears from the table above: engines, data, toolkit, parts, facade, hosts, tools.

## Packages

Each is one commit or a few, through the gate; every example and the embedded CI matrix still build.

### C1. The half release is yanked, and cannot happen again

1. Find why five crates were published on 2026-11-22 (the release workflow and its tag); make the publish step refuse
   unless every crate of the release is listed and a dry run of all passes. Read-only until the cause is known.
2. The user yanks the five 0.2.0 versions (`cargo yank --version 0.2.0 <crate>`; it needs their token: ask, do not
   run it).
3. The fusuma skill's release note is corrected to the list above.

### C2. Small crates merged

| Crate | Lines | Used by | Goes into | When |
|---|---|---|---|---|
| `fusuma-atlas` | 139 | `fusuma-fonts` | `sumie`'s atlas module if chips can take it from there with no new dependency, else `fusuma-fonts` | with SUMIE S2 text |
| `fusuma-platform-console` | 300 | none | `fusuma-cells`, feature `console` | any time |
| `fusuma-cells-panel` | 497 | none | `fusuma-cells`, feature `panel` | any time |
| `fusuma-text` | 612 | 4 crates | `sumie`'s text module, only if Parley then stays out of every chip build | with SUMIE S2 text; else it stays |
| `fusuma-render-integer` | 4 | 8 crates | removed; its users name `sumie` | SUMIE S4 |
| the three `fusuma-render-vello*` | | | removed | SUMIE S4 |
| `fusuma-render` | 6 540 | 21 crates | `sumie` (see "Organisation") | after SUMIE S4 |

For each: move the code with `git mv` so history follows, keep the public paths the `fusuma` facade re-exports, delete
the crate from the workspace, `cargo deny` and `unused-deps` clean.

`fusuma-platform-tui` (538, used by `showcase-tui`): to decide in this package, after reading it: its own crate, or
one text-UI host crate holding terminal, console and panel.

### C3. Phones

1. Check whether `fusuma-platform-desktop` (winit 0.30) builds for `aarch64-linux-android` and `aarch64-apple-ios`.
2. If it does: `fusuma-platform-mobile` shrinks to what phones share (lifecycle, soft keyboard, insets, back) as a
   module the windowed host uses, and the crate goes. If not: it stays one crate, its `android` / `ios` / `linux`
   features replaced by `cfg(target_os)` on modules and target-gated dependencies.
3. A Linux phone is Wayland: it is a mode of the desktop host, not of the mobile crate.
4. Gradle, JNI and Xcode glue live in `examples/showcase-mobile`, not in a library.

Needs SUMIE S3 (a phone draws on the GPU engine). Not run on hardware unless a device is attached: say so.

### C4. The layers hold

A test in `scripts/ci` reads `cargo metadata` and fails when a crate depends on a layer below its own (the table
above as data). The four breaks listed under "What breaks the layers today" are fixed first, each its own commit.

Partial enforcement: the CI layers gate checks renderer transitive production paths across all targets, platform source rules, and six isolated Fusuma feature trees on the host. It does not yet enforce every edge in the table; see DEPENDENCY-AUDIT D2 for the exact policies and test evidence.

### C5. Palette is the source of the colours

Unverified: nothing in the workspace depends on `fusuma-palette`. Check whether `scripts/design.nu` or the theme
already makes its colours another way. If so, either the generator calls `fusuma-palette` or the difference is
written down in its README. No change to `fusuma-avatars`.

## Result

32 crates become about 22. The first full release (0.3.0, see [REVIEW.md](REVIEW.md)) is made only after C1 and C2
and after SUMIE S4, so no crate that is about to go gets a version.

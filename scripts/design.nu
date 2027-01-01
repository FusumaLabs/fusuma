#!/usr/bin/env nu
# Build the design-tool files (OpenPencil / Figma `.fig`) from the same constants the toolkit paints with.
#
#   nu scripts/design.nu tokens   write design/tokens/<system>/*.tokens.json and design/spec/<system>.md (W3C design tokens
#                                 and the written spec), from `Theme` and `Palette` (crates/fusuma-ui/tests/design.rs)
#   nu scripts/design.nu generate write crates/fusuma-ui/src/generated.rs (the `Palette` constants and each system's `Theme` without hooks)
#                                 from design/palettes and design/systems/*.toml: the spec is the source, the Rust follows
#   nu scripts/design.nu build    write dist/design/fusuma.fig: the tokens as variables, drawn by design/build.js
#   nu scripts/design.nu verify   fail when the built .fig does not carry exactly the token variables (names and values)
#                                 the Foundations and Controls frames, and what the Controls page draws (tick arm, hatch step, dot step)
#   nu scripts/design.nu check    fail when the checked-in tokens or spec are stale (what CI runs, no bun needed)
#
# A folder under design/tokens is a variable collection, a file a mode; the system's own file (`<system>.tokens.json`)
# is the default mode. For build/verify first run `bun install --cwd design/tooling --frozen-lockfile --ignore-scripts`.

# How many token leaves a parsed token tree holds (a node with `$value` is a leaf).
export def leaves [node: record]: nothing -> int {
    if ("$value" in ($node | columns)) {
        1
    } else {
        $node | values | each { |v| if ($v | describe | str starts-with "record") { leaves $v } else { 0 } } | append 0 | math sum
    }
}

# The token files of a system, its own (default mode) first: `[<system>.tokens.json, ...the others sorted]`.
export def system_files [system: string, all: list<string>]: nothing -> list<string> {
    let own = ($all | where { ($in | path basename) == $"($system).tokens.json" })
    let rest = ($all | where { ($in | path basename) != $"($system).tokens.json" } | sort)
    $own | append $rest
}

# `Color::rgb(r, g, b)` of a `#rrggbb` token value.
export def rgb [hex: string]: nothing -> string {
    let h = ($hex | str replace '#' '')
    let r = ($h | str substring 0..<2 | $"0x($in)" | into int)
    let g = ($h | str substring 2..<4 | $"0x($in)" | into int)
    let b = ($h | str substring 4..<6 | $"0x($in)" | into int)
    $"Color::rgb\(($r), ($g), ($b)\)"
}

# All roles must be present in both modes; misspellings must not disappear silently.
const M3_ROLES = [primary-container on-primary-container secondary on-secondary secondary-container on-secondary-container tertiary on-tertiary tertiary-container on-tertiary-container on-error error-container on-error-container inverse-surface inverse-on-surface inverse-primary surface-dim surface-bright surface-container-lowest surface-container-low surface-container surface-container-high surface-container-highest]

export def m3-checked [group: record, name: string]: nothing -> record {
    if ($group | columns | sort) != ($M3_ROLES | sort) {
        error make { msg: $"($name): m3 requires exactly the 23 Material role names; check for missing or unknown keys" }
    }
    for r in $M3_ROLES {
        let token = ($group | get $r)
        if ($token | describe) !~ '^record' or ($token | columns | sort) != ['$type' '$value'] or ($token | get '$type') != 'color' or ($token | get '$value' | describe) != 'string' or ($token | get '$value') !~ '^#[0-9a-fA-F]{6}$' {
            error make { msg: $"($name): m3.($r) must be a color token with a #rrggbb value" }
        }
    }
    $group
}

# Refuse a partial pair before generating either mode.
export def m3-pair-checked [dark: any, light: any, name: string]: nothing -> nothing {
    if ($dark == null) != ($light == null) {
        error make { msg: $"($name): m3 must be present in both dark and light modes" }
    }
}

# The Rust source of every palette in design/palettes: one `Palette` constant each, from the dark and the light token file.
export def palettes_rs [dir: string]: nothing -> string {
    mut out = "//! The palettes, made from `design/palettes/<name>/*.tokens.json` by `nu scripts/design.nu generate`. Do not edit: change the\n//! tokens and generate again.\n\nuse fusuma_render::{Color, CornerKind, CornerSet, CornerStyle, Font};\n\nuse crate::decor::{Backdrop, Decor};\nuse crate::elevation::ElevationStyle;\nuse crate::select_fx::SelectFx;\nuse crate::theme::{Colors, CompactDensity, Density, Fonts, Hooks, MotionTimes, Palette, Radii, RoleMetrics, Spacing, TextSizes, Theme};\n"
    let roles = [background surface surface-raised border border-strong text text-muted text-disabled primary primary-hover primary-active on-primary danger success warning info]
    $out += "use crate::palette_m3::{M3Pair, M3Roles};\n"
    for entry in (ls $dir | where type == dir | sort-by name) {
        let name = ($entry.name | path basename)
        let const_name = ($name | str replace --all '-' '_' | str uppercase)
        $out += $"\n/// The `($name)` palette, from design/palettes/($name).\npub\(crate\) const ($const_name): Palette = Palette {\n    name: \"($name)\",\n"
        let dark = (open $"($entry.name)/($name).tokens.json")
        let light = (open $"($entry.name)/($name)-light.tokens.json")
        let dm = ($dark | get -o m3)
        let lm = ($light | get -o m3)
        m3-pair-checked $dm $lm $name
        for mode in [[field data]; [dark $dark] [light $light]] {
            let colors = $mode.data.color
            $out += $"    ($mode.field): Colors {\n"
            for r in $roles {
                $out += $"        ($r | str replace --all '-' '_'): (rgb ($colors | get $r | get '$value')),\n"
            }
            $out += "    },\n"
        }
        if $dm == null {
            $out += "    m3: None,\n"
        } else {
            $out += "    m3: Some(&M3Pair {\n"
            for mode in [[field data]; [dark $dm] [light $lm]] {
                let m = (m3-checked $mode.data $"($name) ($mode.field)")
                $out += $"        ($mode.field): M3Roles {\n"
                for r in $M3_ROLES {
                    $out += $"            ($r | str replace --all '-' '_'): (rgb ($m | get $r | get '$value')),\n"
                }
                $out += "        },\n"
            }
            $out += "    }),\n"
        }
        $out += "};\n"
    }
    $out
}

const FONTS = {sans: "Sans", sans-medium: "SansMedium", sans-semibold: "SansSemibold", sans-bold: "SansBold", mono: "Mono", bitmap: "Bitmap", icons: "Icons"}

# Design font roles map to renderer variants; unknown names fail rather than falling back to another weight.
export def font-name [name: string]: nothing -> string {
    $FONTS | get $name
}
const CORNER_KINDS = {round: "Round", chamfer: "Chamfer", scoop: "Scoop"}
const CORNER_BITS = {top-left: 1, top-right: 2, bottom-right: 4, bottom-left: 8}
const ELEVATIONS = {off: "Off", sheets: "Sheets", blur: "Blur"}

# Role metrics are authoritative data: reject missing, zero, overflowing or unknown fields.
export def role-metrics-checked [metrics: record, name: string]: nothing -> record {
    if ($metrics | columns | sort) != [font_size line_height tracking_64] {
        error make {msg: $"($name): text role requires font_size, line_height, tracking_64"}
    }
    for key in [font_size line_height tracking_64] {
        let n = ($metrics | get $key)
        let min = if $key == 'tracking_64' { 0 } else { 1 }
        let max = if $key == 'tracking_64' { 65535 } else { 4294967295 }
        if ($n | describe) != 'int' or $n < $min or $n > $max {
            error make {msg: $"($name): invalid text role ($key)"}
        }
    }
    $metrics
}

# Reject misspelled compact keys rather than silently ignoring them.
export def compact-checked [compact: record, name: string]: nothing -> record {
    if ($compact | columns | sort) != [control_height min_target padding_step row_height] {
        error make { msg: $"($name): density.compact requires exactly control_height, min_target, padding_step, row_height" }
    }
    if $compact.padding_step != 1 {
        error make { msg: $"($name): density.compact.padding_step must be 1" }
    }
    $compact
}

# A design may flatten page cards; reject non-booleans instead of emitting invalid or ambiguous Rust.
export def flat-cards [decor: record, name: string]: nothing -> bool {
    let value = ($decor | get -o flat_cards | default false)
    if ($value | describe) != "bool" {
        error make { msg: $"($name): decor.flat_cards must be a boolean" }
    }
    $value
}

# Validate the optional scene and frost tokens before generating Rust.
export def glass-decor [decor: record, name: string]: nothing -> record {
    let allowed = [ticks hatch dots frame lattice bar outline quiet_splitter flat_cards backdrop frost_panels frost_floor frost_saturation edge_light frost_blur frost_tint chase_loading select_fx]
    let unknown = ($decor | columns | where { $in not-in $allowed })
    if not ($unknown | is-empty) {
        error make { msg: $"($name): unknown decor keys: ($unknown | str join ', ')" }
    }
    let backdrop = ($decor | get -o backdrop | default 'none')
    if ($backdrop | describe) != 'string' or $backdrop not-in [none blobs] {
        error make { msg: $"($name): decor.backdrop must be none or blobs" }
    }
    let panels = ($decor | get -o frost_panels | default false)
    if ($panels | describe) != 'bool' {
        error make { msg: $"($name): decor.frost_panels must be a boolean" }
    }
    mut result = {backdrop: (if $backdrop == 'blobs' { 'Blobs' } else { 'None' }), panels: $panels}
    for spec in [[key fallback max]; [frost_floor 0 255] [frost_saturation 1000 65535] [edge_light 0 255] [frost_blur 6 255] [frost_tint 140 255]] {
        let value = ($decor | get -o $spec.key | default $spec.fallback)
        if ($value | describe) != 'int' or $value < 0 or $value > $spec.max {
            error make { msg: $"($name): decor.($spec.key) must be an integer in 0..($spec.max)" }
        }
        $result = ($result | upsert $spec.key $value)
    }
    $result
}

# The Rust of each design system's `Theme` without its hooks, from design/systems/<id>.toml: `pub(crate) const <ID>_THEME`.
export def themes_rs [dir: string]: nothing -> string {
    mut out = ""
    for f in (ls $dir | where name =~ '\.toml$' | sort-by name) {
        let id = ($f.name | path parse | get stem)
        let t = (open $f.name)
        let compact = (compact-checked $t.density.compact $f.name)
        let glass = (glass-decor $t.decor $f.name)
        let c = ($id | str replace --all '-' '_' | str uppercase)
        let pal = ($t.palette | str replace --all '-' '_' | str uppercase)
        let font = { |k| font-name ($t.font | get $k) }
        if $id == 'material3' {
            let m = $t.m3
            $out += $"\n/// Material 3 dimensions and interaction tokens from design/systems/material3.toml.\npub\(crate\) const MATERIAL3_TOKENS: crate::M3Tokens = crate::M3Tokens {\n"
            $out += $"    shape: crate::M3Shape { none: ($m.shape.none), extra_small: ($m.shape.extra_small), small: ($m.shape.small), medium: ($m.shape.medium), large: ($m.shape.large), extra_large: ($m.shape.extra_large), full: ($m.shape.full) },\n"
            $out += $"    state: crate::M3States { hover: ($m.state.hover), focus: ($m.state.focus), press: ($m.state.press), drag: ($m.state.drag), disabled_container: ($m.state.disabled_container), disabled_content: ($m.state.disabled_content) },\n"
            $out += $"    size: crate::M3Sizes { field_height: ($m.size.field_height), touch_target: ($m.size.touch_target), button_padding: ($m.size.button_padding), checkbox: ($m.size.checkbox), checkbox_radius: ($m.size.checkbox_radius), radio: ($m.size.radio), switch_width: ($m.size.switch_width), switch_height: ($m.size.switch_height), switch_thumb_off: ($m.size.switch_thumb_off), switch_thumb_on: ($m.size.switch_thumb_on), switch_thumb_pressed: ($m.size.switch_thumb_pressed), chip_height: ($m.size.chip_height), navigation_bar: ($m.size.navigation_bar), navigation_rail: ($m.size.navigation_rail), drawer: ($m.size.drawer) },\n"
            $out += $"    elevation: crate::M3Elevation { levels: [($m.elevation.levels | str join ', ')], blur: [($m.elevation.blur | str join ', ')], offset: [($m.elevation.offset | str join ', ')], shadow_alpha: ($m.elevation.shadow_alpha), flat_level: ($m.elevation.flat_level), raised_level: ($m.elevation.raised_level), lifted_level: ($m.elevation.lifted_level), dialog_level: ($m.elevation.dialog_level), menu_level: ($m.elevation.menu_level), toast_level: ($m.elevation.toast_level) },\n"
            let roles = {container: Container, container_high: ContainerHigh, inverse: Inverse}
            $out += $"    surface: crate::M3Surfaces { dialog: crate::M3Surface::($roles | get $m.surface.dialog), menu: crate::M3Surface::($roles | get $m.surface.menu), toast: crate::M3Surface::($roles | get $m.surface.toast) },\n};\n"
        }
        $out += $"\n/// The `($id)` design without its hooks, from design/systems/($id).toml.\npub\(crate\) const ($c)_THEME: Theme = Theme {\n"
        $out += $"    colors: ($pal).dark,\n    m3: None,\n    m3_scale: 100,\n"
        $out += $"    spacing: Spacing { xs: ($t.space.xs), sm: ($t.space.sm), md: ($t.space.md), lg: ($t.space.lg) },\n"
        $out += $"    radii: Radii { sm: ($t.radius.sm), md: ($t.radius.md), lg: ($t.radius.lg) },\n"
        let text_role = { |role|
            let m = (role-metrics-checked ($t.text | get $role) $"($f.name): text.($role)")
            $"RoleMetrics::new\(($m.font_size), ($m.line_height), ($m.tracking_64)\)"
        }
        $out += $"    text: TextSizes { caption: (do $text_role caption), body: (do $text_role body), title: (do $text_role title), icon: ($t.text.icon) },\n"
        $out += $"    fonts: Fonts { body: Font::(do $font body), title: Font::(do $font title), mono: Font::(do $font mono), icons: Font::(do $font icons) },\n"
        $out += $"    control_height: ($t.size.control_height),\n    density: Density::Comfortable,\n    compact: CompactDensity { control_height: ($compact.control_height), row_height: ($compact.row_height), min_target: ($compact.min_target), padding_step: ($compact.padding_step) },\n    elevation: ($t.size.elevation),\n"
        $out += $"    elevation_style: ElevationStyle::($ELEVATIONS | get $t.elevation_style),\n    elevation_blur: ($t.elevation_blur),\n"
        $out += $"    border_width: ($t.size.border),\n    indicator: ($t.size.indicator),\n    track_height: ($t.size.track_height),\n"
        $out += $"    motion: MotionTimes { fast_ms: ($t.motion.fast), normal_ms: ($t.motion.normal), slow_ms: ($t.motion.slow), bar_hold_ms: ($t.motion.bar_hold), bar_fade_ms: ($t.motion.bar_fade) },\n"
        $out += $"    hooks: Hooks::NONE,\n    cells: ($t.cells),\n"
        $out += $"    decor: Decor { ticks: ($t.decor.ticks), hatch: ($t.decor.hatch), dots: ($t.decor.dots), frame: ($t.decor.frame), lattice: ($t.decor.lattice), bar: ($t.decor.bar), outline: ($t.decor.outline), quiet_splitter: ($t.decor | get -o quiet_splitter | default false), flat_cards: (flat-cards $t.decor $f.name), backdrop: Backdrop::($glass.backdrop), frost_panels: ($glass.panels), frost_floor: ($glass.frost_floor), frost_saturation: ($glass.frost_saturation), edge_light: ($glass.edge_light), frost_blur: ($t.decor | get -o frost_blur | default 6), frost_tint: ($t.decor | get -o frost_tint | default 140), chase_loading: ($t.decor | get -o chase_loading | default false), select_fx: SelectFx::(select-fx $t.decor) },\n"
        # The corners: a kind and the list of corners it is applied to (all of them when the list is left out).
        let kind = ($t | get -o corner.kind | default "round")
        let set = ($t | get -o corner.set | default [top-left top-right bottom-right bottom-left])
        let bits = ($set | each { |c| $CORNER_BITS | get $c } | math sum)
        $out += $"    corner_style: CornerStyle { kind: CornerKind::($CORNER_KINDS | get $kind), set: CornerSet::from_bits\(($bits)\) },\n"
        $out += "};\n"
    }
    $out
}

# The whole generated file: the palettes, then the themes.
export def generated_rs []: nothing -> string {
    (palettes_rs design/palettes) + (themes_rs design/systems)
}

def "main generate" [] {
    generated_rs | save --force crates/fusuma-ui/src/generated.rs
    ^rustfmt --edition 2024 crates/fusuma-ui/src/generated.rs
    print "wrote crates/fusuma-ui/src/generated.rs"
}

def "main generated" [] {
    let want = (generated_rs)
    let tmp = (mktemp --suffix .rs)
    $want | save --force $tmp
    ^rustfmt --edition 2024 $tmp
    if (open --raw $tmp) != (open --raw crates/fusuma-ui/src/generated.rs) {
        rm $tmp
        error make { msg: "crates/fusuma-ui/src/generated.rs is stale: run `nu scripts/design.nu generate`" }
    }
    rm $tmp
    print "generated Rust: up to date"
}

def "main tokens" [] {
    with-env { FUSUMA_DESIGN_WRITE: "1" } { ^cargo test -q -p fusuma-ui --test design }
    print "wrote design/tokens and design/spec"
}

def "main components" [] {
    with-env { FUSUMA_DESIGN_WRITE: "1" } { ^cargo test -q -p fusuma --features ui-data --test design_catalog }
    print "wrote design/components.json and design/spec/components.md"
}

def "main check" [] {
    main generated
    ^cargo test -q -p fusuma-ui --test design
    ^cargo test -q -p fusuma --features ui-data --test design_catalog
    print "design tokens and spec: up to date"
}

def openpencil [...args: string] {
    let input = $in
    let entry = ("design/tooling/node_modules/@open-pencil/cli/bin/openpencil.js" | path expand)
    if not ($entry | path exists) {
        error make {msg: "OpenPencil is not installed; run bun install --cwd design/tooling --frozen-lockfile --ignore-scripts"}
    }
    let result = ($input | ^bun $entry ...$args | complete)
    if $result.exit_code != 0 {
        error make {msg: $"OpenPencil failed (exit ($result.exit_code)): ($result.stderr | str trim)"}
    }
    $result.stdout
}

def "main build" [--out: string = "dist/design/fusuma.fig"] {
    let tmp = (mktemp --directory)
    let base = $"($tmp)/base.html"
    "<div></div>" | save --force $base
    let fig = $"($tmp)/fusuma.fig"
    openpencil -- import $base -o $fig | ignore
    # One import per system: each folder is a collection, each file a mode.
    for entry in (ls design/tokens | where type == dir | sort-by name) {
        let dir = ($entry.name | path expand)
        let system = ($dir | path basename)
        let files = (system_files $system (glob $"($dir)/*.tokens.json") | each { |f|
            { path: $"($system)/($f | path basename)", text: (open --raw $f) }
        })
        { files: $files } | to json | save --force $"($tmp)/args.json"
        let res = (openpencil -- tool call import_design_tokens $fig --args-file $"($tmp)/args.json" --write | lines | where { $in !~ '^Written to' } | str join "\n" | from json)
        print $"($system): ($res.added) variables, ($res.skipped | length) skipped"
    }
    # The palettes: a collection each (dark and light mode), drawn on the Palettes page.
    for entry in (ls design/palettes | where type == dir | sort-by name) {
        let dir = ($entry.name | path expand)
        let name = ($dir | path basename)
        let files = (system_files $name (glob $"($dir)/*.tokens.json") | each { |f|
            { path: $"palette-($name)/($f | path basename)", text: (open --raw $f) }
        })
        { files: $files } | to json | save --force $"($tmp)/args.json"
        openpencil -- tool call import_design_tokens $fig --args-file $"($tmp)/args.json" --write | ignore
    }
    # The component catalog goes in as a constant: the script runs in the editor and reads no files.
    let catalog = (open design/components.json | get components | to json --raw)
    print ($"const CATALOG = ($catalog);\n(open --raw design/build.js)" | openpencil -- eval $fig --stdin --write)
    mkdir ($out | path dirname)
    cp $fig $out
    print $"wrote ($out)"
}

# The token leaves of a parsed tree as `{ name: "group/name", value: <the value> }` rows.
export def flat [node: record, prefix: string = ""]: nothing -> list<record> {
    $node | transpose key val | each { |row|
        let name = (if $prefix == "" { $row.key } else { $"($prefix)/($row.key)" })
        if ($row.val | describe | str starts-with "record") {
            if ("$value" in ($row.val | columns)) { [{ name: $name, value: ($row.val | get '$value') }] } else { flat $row.val $name }
        } else { [] }
    } | flatten
}

# The #rrggbb of a token value, without its alpha byte (`open-pencil variables` prints no alpha).
def opaque [value: any]: nothing -> string {
    let s = ($value | into string)
    if ($s | str starts-with "#") and (($s | str length) == 9) { $s | str substring 0..<7 } else { $s }
}

# The alpha byte of a #rrggbbaa token value, 255 for a #rrggbb one, null for what is not a colour.
def alpha_of [value: any]: nothing -> any {
    let s = ($value | into string)
    if not ($s | str starts-with "#") { null } else if ($s | str length) == 9 { ("0x" + ($s | str substring 7..9)) | into int } else { 255 }
}

# The variables of the collection row `col` in the output of `open-pencil variables --json` (since 0.18 one flat list with a collectionId).
def variables_of [doc: record, col: list<record>]: nothing -> list<record> {
    let id = ($col | first | get id)
    $doc.variables | where collectionId == $id
}

# The names of all frames of the file, on all its pages (`open-pencil find` looks at the first page only).
def frame_names [fig: string]: nothing -> list<string> {
    let js = "const out = []; const walk = (x) => { if (x.type === 'FRAME') out.push(x.name); (x.children || []).forEach(walk); }; figma.root.children.forEach(walk); return JSON.stringify(out);"
    $js | openpencil -- eval $fig --stdin | from json | from json
}

def "main verify" [--fig: string = "dist/design/fusuma.fig"] {
    let doc = (openpencil -- variables $fig --json | from json)
    let alphas = (open --raw design/alpha.js | openpencil -- eval $fig --stdin | from json | from json)
    mut errors = []
    mut count = 0
    for entry in (ls design/tokens | where type == dir | sort-by name) {
        let system = ($entry.name | path basename)
        let want = (flat (open $"($entry.name)/($system).tokens.json"))
        let col = ($doc.collections | where name == $system)
        if ($col | is-empty) { $errors = ($errors | append $"collection ($system) is missing"); continue }
        let have = (variables_of $doc $col)
        $count += ($have | length)
        if ($want | length) != ($have | length) {
            $errors = ($errors | append $"($system): ($have | length) variables, the tokens define ($want | length)")
        }
        # Every token is a variable of the same name and the same (default mode) value.
        for w in $want {
            let h = ($have | where name == $w.name)
            if ($h | is-empty) { $errors = ($errors | append $"($system): ($w.name) is missing") } else if (($h | first | get value | into string) != (opaque $w.value)) {
                $errors = ($errors | append $"($system): ($w.name) is ($h | first | get value), the tokens say ($w.value)")
            } else {
                let want_a = (alpha_of $w.value)
                let have_a = ($alphas | get -o $system | default {} | get -o $w.name)
                if $want_a != null and $have_a != null and ($want_a - $have_a | math abs) > 1 {
                    $errors = ($errors | append $"($system): ($w.name) has alpha ($have_a), the tokens say ($want_a)")
                }
            }
        }
    }
    # Every palette is a collection of 16 colours whose dark and light values are the tokens.
    for entry in (ls design/palettes | where type == dir | sort-by name) {
        let name = ($entry.name | path basename)
        let col = ($doc.collections | where name == $"palette-($name)")
        if ($col | is-empty) { $errors = ($errors | append $"palette ($name) is missing"); continue }
        let vars = (variables_of $doc $col)
        $count += ($vars | length)
        for w in (flat (open $"($entry.name)/($name).tokens.json")) {
            let h = ($vars | where name == $w.name)
            if ($h | is-empty) { $errors = ($errors | append $"palette ($name): ($w.name) is missing") } else if (($h | first | get value | into string) != ($w.value | into string)) {
                $errors = ($errors | append $"palette ($name): ($w.name) is ($h | first | get value), the tokens say ($w.value)")
            }
        }
    }
    let names = (frame_names $fig)
    let palettes = (ls design/palettes | where type == dir | length)
    let rows = ($names | where $it == "Palette row" | length)
    if $rows < $palettes { $errors = ($errors | append $"($rows) palette rows for ($palettes) palettes") }
    # What the pages draw follows the decoration tokens: tick arm, hatch step, dot step, lattice inset and seal bar width (design/check.js).
    let drawn = (open --raw design/check.js | openpencil -- eval $fig --stdin | from json | from json)
    for entry in (ls design/tokens | where type == dir | sort-by name) {
        let system = ($entry.name | path basename)
        let decor = (open $"($entry.name)/($system).tokens.json" | get decor)
        let got = ($drawn | get -o $system)
        if $got == null { $errors = ($errors | append $"($system): no Controls page"); continue }
        for pair in [[ticks arm] [hatch hatch] [dots dots] [lattice lattice] [bar bar]] {
            let want = ($decor | get -o ($pair | first) | default { '$value': 0 } | get '$value')
            let have = ($got | get ($pair | last))
            if $want != $have { $errors = ($errors | append $"($system): the page draws ($pair | last) ($have), decor/($pair | first) says ($want)") }
        }
    }
    # Every component of the catalog has a card on the Components page of each system.
    let systems_n = (ls design/tokens | where type == dir | length)
    for c in (open design/components.json | get components) {
        let n = ($names | where $it == $"Component ($c.name)" | length)
        for st in ($c.states? | default []) {
            let m = ($names | where $it == $"Component ($c.name) / ($st)" | length)
            if $m < $systems_n { $errors = ($errors | append $"component ($c.name) / ($st): ($m) drawings for ($systems_n) systems") }
        }
        if $n < $systems_n { $errors = ($errors | append $"component ($c.name): ($n) cards for ($systems_n) systems") }
    }
    # Every system draws both pages.
    let systems = (ls design/tokens | where type == dir | length)
    for frame in ["Foundations" "Controls"] {
        let n = ($names | where $it == $frame | length)
        if $n < $systems { $errors = ($errors | append $"($n) ($frame) frames for ($systems) systems") }
    }
    if ($errors | is-not-empty) {
        error make { msg: $"($fig) is out of step with design/tokens, run `just design`:\n(($errors | str join (char nl)))" }
    }
    print $"design file: ($count) variables match the token files by name and value"
}

def main [] {
    print "usage: nu scripts/design.nu tokens | build | verify | check"
}

# The select effect a design names, checked: a typo stops the generator, it does not become a compile error far away.
def select-fx [decor: record] {
    let name = ($decor | get -o select_fx | default 'None')
    let known = [None Glitch Flicker Scan Split]
    if $name not-in $known {
        error make { msg: $"decor.select_fx '($name)' is not one of ($known | str join ', ')" }
    }
    $name
}

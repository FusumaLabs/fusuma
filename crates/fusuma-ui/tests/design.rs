#![allow(
    clippy::unwrap_used,
    clippy::too_many_lines,
    clippy::format_push_string
)]
//! The design as files for design tools: W3C design tokens per system (a folder is a variable collection in Figma or
//! OpenPencil, a file a mode) and a written spec, both made from the same `Theme` and `Palette` constants the toolkit
//! paints with, so the design file cannot drift from the code.
//!
//! The test compares the checked-in files in `design/` with what the constants say and fails when they differ. Run it with
//! `FUSUMA_DESIGN_WRITE=1` (or `nu scripts/design.nu tokens`) to write them again. The palettes (`design/palettes`) and the numbers of each system
//! (`design/systems/*.toml`) go the other way: they are the source, `src/generated.rs` is made from them (`nu scripts/design.nu generate`), and this test fails when
//! the compiled constants differ from the files.

use std::fmt::Write as _;
use std::path::PathBuf;

use fusuma_render::{Color, Font};
use fusuma_ui::{Colors, M3Roles, Palette, Theme};

/// A design system: its name, what it is for, its theme tokens and its colours.
struct System {
    id: &'static str,
    title: &'static str,
    about: &'static str,
    theme: Theme,
    palette: Palette,
}

fn systems() -> [System; 4] {
    [
        System {
            id: "cyberdeck",
            title: "Cyberdeck",
            about: "Near-black, white mono text, one vermilion accent, 1 px outlines, square corners, no shadow; corner ticks, a hatch on the chosen row, a dotted track and a progress bar round the frame.",
            theme: Theme::CYBERDECK,
            palette: Palette::CYBERDECK,
        },
        System {
            id: "glass",
            title: "Glass",
            about: "Frosted cards over an optional soft colour-blob scene, with directional edge light, a periwinkle accent, pill-shaped controls and large corners.",
            theme: Theme::GLASS,
            palette: Palette::GLASS,
        },
        System {
            id: "material3",
            title: "Material 3 baseline",
            about: "Material 3 baseline sizes, shape and state tokens; Inter line-height approximations. The 15 reference type tuples are not painted; full typography metrics and Roboto Medium are deferred.",
            theme: Theme::MATERIAL3,
            palette: Palette::MATERIAL3,
        },
        System {
            id: "fusuma",
            title: "Fusuma",
            about: "Named for the sliding paper door: sumi ink (dark) and washi paper (light), one vermilion accent, small corners, thin outlines; what floats sits on stacked sheets of paper (hard 1 px edges, no blur; a theme can ask for a blurred shadow instead), a bar on the chosen list row like a seal, an underline under the chosen tab.",
            theme: Theme::FUSUMA,
            palette: Palette::WASHI,
        },
    ]
}

fn hex(c: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
}

/// A colour with its alpha when it is not opaque.
fn hex8(c: Color) -> String {
    if c.a == 255 {
        hex(c)
    } else {
        format!("{}{:02x}", hex(c), c.a)
    }
}

/// The roles other design systems name (Material, dodai-ui) that this one has under another name or makes from the
/// 16 it has: (token name, value). Aliases are the same colour, so a tool that asks for `outline` finds `border-strong`.
fn derived(c: &Colors) -> Vec<(&'static str, Color)> {
    use fusuma_ui::mix;
    vec![
        ("on-surface", c.text),
        ("on-surface-variant", c.text_muted),
        ("outline", c.border_strong),
        ("outline-variant", c.border),
        ("focus-ring", c.primary),
        ("link", c.primary),
        ("selection", c.primary.with_alpha(72)),
        ("scrim", Color::rgba(0, 0, 0, 150)),
        ("surface-container-lowest", c.background),
        ("surface-container-low", c.surface),
        ("surface-container", mix(c.surface, c.surface_raised, 500)),
        ("surface-container-high", c.surface_raised),
        (
            "surface-container-highest",
            mix(c.surface_raised, c.border, 500),
        ),
    ]
}

fn m3_roles(m: &M3Roles) -> [(&'static str, Color); 23] {
    [
        ("primary-container", m.primary_container),
        ("on-primary-container", m.on_primary_container),
        ("secondary", m.secondary),
        ("on-secondary", m.on_secondary),
        ("secondary-container", m.secondary_container),
        ("on-secondary-container", m.on_secondary_container),
        ("tertiary", m.tertiary),
        ("on-tertiary", m.on_tertiary),
        ("tertiary-container", m.tertiary_container),
        ("on-tertiary-container", m.on_tertiary_container),
        ("on-error", m.on_error),
        ("error-container", m.error_container),
        ("on-error-container", m.on_error_container),
        ("inverse-surface", m.inverse_surface),
        ("inverse-on-surface", m.inverse_on_surface),
        ("inverse-primary", m.inverse_primary),
        ("surface-dim", m.surface_dim),
        ("surface-bright", m.surface_bright),
        ("surface-container-lowest", m.surface_container_lowest),
        ("surface-container-low", m.surface_container_low),
        ("surface-container", m.surface_container),
        ("surface-container-high", m.surface_container_high),
        ("surface-container-highest", m.surface_container_highest),
    ]
}

fn family(f: Font) -> &'static str {
    match f {
        Font::Sans | Font::SansMedium | Font::SansSemibold | Font::SansBold => "Inter",
        Font::Mono => "JetBrains Mono",
        Font::Bitmap => "Bitmap",
        Font::Icons => "Lucide",
    }
}

/// The colour roles in the order the tokens and the spec list them: (token name, value).
fn roles(c: &Colors) -> [(&'static str, Color); 16] {
    [
        ("background", c.background),
        ("surface", c.surface),
        ("surface-raised", c.surface_raised),
        ("border", c.border),
        ("border-strong", c.border_strong),
        ("text", c.text),
        ("text-muted", c.text_muted),
        ("text-disabled", c.text_disabled),
        ("primary", c.primary),
        ("primary-hover", c.primary_hover),
        ("primary-active", c.primary_active),
        ("on-primary", c.on_primary),
        ("danger", c.danger),
        ("success", c.success),
        ("warning", c.warning),
        ("info", c.info),
    ]
}

/// Every number the theme says, as (group/name, value).
fn numbers(t: &Theme) -> Vec<(String, u32)> {
    let mut v = vec![
        ("space/xs", t.spacing.xs),
        ("space/sm", t.spacing.sm),
        ("space/md", t.spacing.md),
        ("space/lg", t.spacing.lg),
        ("radius/sm", t.radii.sm),
        ("radius/md", t.radii.md),
        ("radius/lg", t.radii.lg),
        ("text/caption", t.text.caption.line_height),
        ("text/caption-font-size", t.text.caption.font_size),
        (
            "text/caption-tracking-64",
            u32::from(t.text.caption.tracking_64),
        ),
        ("text/body", t.text.body.line_height),
        ("text/body-font-size", t.text.body.font_size),
        ("text/body-tracking-64", u32::from(t.text.body.tracking_64)),
        ("text/title", t.text.title.line_height),
        ("text/title-font-size", t.text.title.font_size),
        (
            "text/title-tracking-64",
            u32::from(t.text.title.tracking_64),
        ),
        ("text/icon", t.text.icon),
        ("size/control-height", t.control_height),
        ("density/compact-control-height", t.compact.control_height),
        ("density/compact-row-height", t.compact.row_height),
        ("density/compact-min-target", t.compact.min_target),
        (
            "density/compact-padding-step",
            u32::from(t.compact.padding_step),
        ),
        ("size/border", t.border_width),
        ("size/indicator", t.indicator),
        ("size/track-height", t.track_height),
        ("size/elevation", t.elevation),
        ("decor/ticks", t.decor.ticks),
        ("decor/hatch", t.decor.hatch),
        ("decor/dots", t.decor.dots),
        ("decor/lattice", t.decor.lattice),
        ("decor/bar", t.decor.bar),
        ("corner/kind", t.corner_style.kind as u32),
        ("corner/set", u32::from(t.corner_style.set.bits())),
        ("motion/fast", t.motion.fast_ms),
        ("motion/normal", t.motion.normal_ms),
        ("motion/slow", t.motion.slow_ms),
    ];
    let mut out: Vec<_> = v.drain(..).map(|(k, n)| (k.to_string(), n)).collect();
    if let Some(m) = t.m3 {
        for (name, value) in [
            ("shape/none", m.shape.none),
            ("shape/extra-small", m.shape.extra_small),
            ("shape/small", m.shape.small),
            ("shape/medium", m.shape.medium),
            ("shape/large", m.shape.large),
            ("shape/extra-large", m.shape.extra_large),
            ("shape/full", m.shape.full),
            ("state/hover", m.state.hover),
            ("state/focus", m.state.focus),
            ("state/press", m.state.press),
            ("state/drag", m.state.drag),
            ("state/disabled-container", m.state.disabled_container),
            ("state/disabled-content", m.state.disabled_content),
            ("m3-size/field-height", m.size.field_height),
            ("m3-size/touch-target", m.size.touch_target),
            ("m3-size/button-padding", m.size.button_padding),
            ("m3-size/checkbox", m.size.checkbox),
            ("m3-size/checkbox-radius", m.size.checkbox_radius),
            ("m3-size/radio", m.size.radio),
            ("m3-size/switch-width", m.size.switch_width),
            ("m3-size/switch-height", m.size.switch_height),
            ("m3-size/switch-thumb-off", m.size.switch_thumb_off),
            ("m3-size/switch-thumb-on", m.size.switch_thumb_on),
            ("m3-size/switch-thumb-pressed", m.size.switch_thumb_pressed),
            ("m3-size/chip-height", m.size.chip_height),
            ("m3-size/navigation-bar", m.size.navigation_bar),
            ("m3-size/navigation-rail", m.size.navigation_rail),
            ("m3-size/drawer", m.size.drawer),
        ] {
            out.push((name.to_owned(), value));
        }
        for level in 0..6 {
            out.push((
                format!("m3-elevation/level-{level}"),
                m.elevation.levels[level],
            ));
            out.push((
                format!("m3-elevation/blur-{level}"),
                m.elevation.blur[level],
            ));
            out.push((
                format!("m3-elevation/offset-{level}"),
                m.elevation.offset[level],
            ));
        }
        out.push((
            "m3-elevation/shadow-alpha".to_owned(),
            u32::from(m.elevation.shadow_alpha),
        ));
        for (name, level) in [
            ("m3-elevation/flat-level", m.elevation.flat_level),
            ("m3-elevation/raised-level", m.elevation.raised_level),
            ("m3-elevation/lifted-level", m.elevation.lifted_level),
            ("m3-elevation/dialog-level", m.elevation.dialog_level),
            ("m3-elevation/menu-level", m.elevation.menu_level),
            ("m3-elevation/toast-level", m.elevation.toast_level),
        ] {
            out.push((name.to_owned(), level as u32));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// The tokens of one mode as W3C design-token JSON, groups nested by the first path segment.
fn tokens(t: &Theme, colors: &Colors, m3: Option<&M3Roles>) -> String {
    let t = if t.m3.is_some() {
        t.with_colors(*colors)
    } else {
        *t
    };
    let t = &t;
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    let mut add = |group: &str, name: &str, ty: &str, value: String| {
        let leaf = format!("\"{name}\":{{\"$type\":\"{ty}\",\"$value\":{value}}}");
        match groups.iter_mut().find(|(g, _)| g == group) {
            Some((_, l)) => l.push(leaf),
            None => groups.push((group.to_string(), vec![leaf])),
        }
    };
    for (name, c) in roles(colors) {
        add("color", name, "color", format!("\"{}\"", hex(c)));
    }
    // M3 calls Fusuma's danger role error; retain both token names.
    add(
        "color",
        "error",
        "color",
        format!("\"{}\"", hex(colors.danger)),
    );
    let fallback = M3Roles::derive(colors);
    let extra = m3_roles(m3.unwrap_or(&fallback));
    for (name, c) in derived(colors) {
        let c = match (m3, name) {
            (Some(m), "focus-ring" | "link") => m.secondary,
            (Some(_), "selection") => colors.primary.with_alpha(71),
            (Some(_), "scrim") => Color::BLACK,
            _ => extra
                .iter()
                .find(|(n, _)| *n == name)
                .map_or(c, |(_, c)| *c),
        };
        add("color", name, "color", format!("\"{}\"", hex8(c)));
    }
    for (name, c) in extra {
        if !name.starts_with("surface-container") {
            add("color", name, "color", format!("\"{}\"", hex(c)));
        }
    }
    // What a button and a list row look like in each state, as the theme's own hooks say.
    {
        use fusuma_ui::{ButtonState as St, ButtonVariant as Var};
        let states = [
            ("idle", St::Idle),
            ("hover", St::Hovered),
            ("pressed", St::Pressed),
            ("disabled", St::Disabled),
        ];
        for (vname, v) in [
            ("primary", Var::Primary),
            ("secondary", Var::Secondary),
            ("ghost", Var::Ghost),
        ] {
            for (sname, st) in states {
                let b = t.button(v, st);
                let none = Color::rgba(0, 0, 0, 0);
                add(
                    "button",
                    &format!("{vname}-{sname}-bg"),
                    "color",
                    format!("\"{}\"", hex8(b.background)),
                );
                add(
                    "button",
                    &format!("{vname}-{sname}-border"),
                    "color",
                    format!("\"{}\"", hex8(b.border.unwrap_or(none))),
                );
                add(
                    "button",
                    &format!("{vname}-{sname}-fg"),
                    "color",
                    format!("\"{}\"", hex8(b.text)),
                );
            }
        }
        add(
            "button",
            "radius",
            "number",
            t.button(Var::Primary, St::Idle).radius.to_string(),
        );
        for (label, st, sel) in [
            ("chosen", St::Idle, true),
            ("idle", St::Idle, false),
            ("hover", St::Hovered, false),
            ("pressed", St::Pressed, false),
        ] {
            let i = t.item(st, sel);
            let none = Color::rgba(0, 0, 0, 0);
            add(
                "item",
                &format!("{label}-fill"),
                "color",
                format!("\"{}\"", hex8(i.fill.unwrap_or(none))),
            );
            add(
                "item",
                &format!("{label}-fg"),
                "color",
                format!("\"{}\"", hex8(i.text)),
            );
        }
    }
    for (path, n) in numbers(t) {
        let (group, name) = path.split_once('/').unwrap();
        // Durations are plain numbers of milliseconds: a design tool has no duration variable.
        let (ty, value) = ("number", n.to_string());
        add(group, name, ty, value);
    }
    if let Some(m) = t.m3 {
        let role = |s| match s {
            fusuma_ui::M3Surface::Container => "container",
            fusuma_ui::M3Surface::ContainerHigh => "container-high",
            fusuma_ui::M3Surface::Inverse => "inverse",
        };
        for (name, surface) in [
            ("dialog", m.surface.dialog),
            ("menu", m.surface.menu),
            ("toast", m.surface.toast),
        ] {
            add(
                "m3-surface",
                name,
                "string",
                format!("\"{}\"", role(surface)),
            );
        }
    }
    if t.decor.frost_panels {
        for (name, value) in [
            ("frost-blur", u32::from(t.decor.frost_blur)),
            ("frost-tint", u32::from(t.decor.frost_tint)),
            ("frost-floor", u32::from(t.decor.frost_floor)),
            ("frost-saturation", u32::from(t.decor.frost_saturation)),
            ("edge-light", u32::from(t.decor.edge_light)),
        ] {
            add("decor", name, "number", value.to_string());
        }
        let scene = match t.decor.backdrop {
            fusuma_ui::Backdrop::None => "none",
            fusuma_ui::Backdrop::Blobs => "blobs",
        };
        add("decor", "backdrop", "string", format!("\"{scene}\""));
    }
    add(
        "font",
        "body",
        "string",
        format!("\"{}\"", family(t.fonts.body)),
    );
    add(
        "font",
        "title",
        "string",
        format!("\"{}\"", family(t.fonts.title)),
    );
    add(
        "font",
        "mono",
        "string",
        format!("\"{}\"", family(t.fonts.mono)),
    );
    let mut out = String::from("{");
    for (i, (g, leaves)) in groups.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        write!(out, "\"{g}\":{{{}}}", leaves.join(",")).unwrap();
    }
    out.push_str("}\n");
    out
}

/// The colours of one palette mode as design-token JSON: the 16 roles under `color`, nothing else.
fn palette_tokens(colors: &Colors, m3: Option<&M3Roles>) -> String {
    let leaves: Vec<String> = roles(colors)
        .iter()
        .map(|(n, c)| format!("\"{n}\":{{\"$type\":\"color\",\"$value\":\"{}\"}}", hex(*c)))
        .collect();
    let extra = m3.map_or_else(String::new, |m| {
        let leaves: Vec<_> = m3_roles(m)
            .iter()
            .map(|(n, c)| format!("\"{n}\":{{\"$type\":\"color\",\"$value\":\"{}\"}}", hex(*c)))
            .collect();
        format!(",\"m3\":{{{}}}", leaves.join(","))
    });
    format!("{{\"color\":{{{}}}{extra}}}\n", leaves.join(","))
}

fn lum(c: Color) -> f64 {
    let f = |v: u8| {
        let v = f64::from(v) / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
}

fn contrast(a: Color, b: Color) -> f64 {
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// The baseline role pairs: text at 4.5:1 and the functional outline at 3:1.
fn material_pairs(c: &Colors, m: &M3Roles) -> Vec<(&'static str, Color, Color, f64)> {
    vec![
        ("on-primary / primary", c.on_primary, c.primary, 4.5),
        (
            "on-primary-container / primary-container",
            m.on_primary_container,
            m.primary_container,
            4.5,
        ),
        ("on-secondary / secondary", m.on_secondary, m.secondary, 4.5),
        (
            "on-secondary-container / secondary-container",
            m.on_secondary_container,
            m.secondary_container,
            4.5,
        ),
        ("on-tertiary / tertiary", m.on_tertiary, m.tertiary, 4.5),
        (
            "on-tertiary-container / tertiary-container",
            m.on_tertiary_container,
            m.tertiary_container,
            4.5,
        ),
        ("on-error / error", m.on_error, c.danger, 4.5),
        (
            "on-error-container / error-container",
            m.on_error_container,
            m.error_container,
            4.5,
        ),
        (
            "inverse-on-surface / inverse-surface",
            m.inverse_on_surface,
            m.inverse_surface,
            4.5,
        ),
        (
            "inverse-primary / inverse-surface",
            m.inverse_primary,
            m.inverse_surface,
            4.5,
        ),
        ("on-surface / surface", c.text, c.background, 4.5),
        (
            "on-surface-variant / surface",
            c.text_muted,
            c.background,
            4.5,
        ),
        ("on-surface / surface-dim", c.text, m.surface_dim, 4.5),
        ("on-surface / surface-bright", c.text, m.surface_bright, 4.5),
        (
            "on-surface / surface-container-lowest",
            c.text,
            m.surface_container_lowest,
            4.5,
        ),
        (
            "on-surface / surface-container-low",
            c.text,
            m.surface_container_low,
            4.5,
        ),
        (
            "on-surface / surface-container",
            c.text,
            m.surface_container,
            4.5,
        ),
        (
            "on-surface / surface-container-high",
            c.text,
            m.surface_container_high,
            4.5,
        ),
        (
            "on-surface / surface-container-highest",
            c.text,
            m.surface_container_highest,
            4.5,
        ),
        (
            "on-surface-variant / surface-dim",
            c.text_muted,
            m.surface_dim,
            4.5,
        ),
        (
            "on-surface-variant / surface-bright",
            c.text_muted,
            m.surface_bright,
            4.5,
        ),
        (
            "on-surface-variant / surface-container-lowest",
            c.text_muted,
            m.surface_container_lowest,
            4.5,
        ),
        (
            "on-surface-variant / surface-container-low",
            c.text_muted,
            m.surface_container_low,
            4.5,
        ),
        (
            "on-surface-variant / surface-container",
            c.text_muted,
            m.surface_container,
            4.5,
        ),
        (
            "on-surface-variant / surface-container-high",
            c.text_muted,
            m.surface_container_high,
            4.5,
        ),
        (
            "on-surface-variant / surface-container-highest",
            c.text_muted,
            m.surface_container_highest,
            4.5,
        ),
        ("outline / surface", c.border_strong, c.background, 3.0),
    ]
}

/// The written spec of one system.
fn spec(s: &System) -> String {
    let (t, p) = (&s.theme, &s.palette);
    let mut o = String::new();
    writeln!(o, "# {} design spec\n", s.title).unwrap();
    writeln!(o, "{}\n", s.about).unwrap();
    writeln!(o, "Generated from `Theme` and `Palette` by `crates/fusuma-ui/tests/design.rs`; do not edit. The tokens are in `design/tokens/{}/`, the design file is built with `nu scripts/design.nu build`.\n", s.id).unwrap();
    writeln!(o, "## Colour roles\n").unwrap();
    writeln!(
        o,
        "| role | dark | light | contrast dark | contrast light |"
    )
    .unwrap();
    writeln!(o, "| --- | --- | --- | --- | --- |").unwrap();
    let (d, l) = (roles(&p.dark), roles(&p.light));
    for ((name, dc), (_, lc)) in d.iter().zip(l.iter()) {
        // Text roles are read on the surface, the rest are shown against the page.
        let on = |c: &Colors| {
            if name.starts_with("text")
                || matches!(*name, "primary" | "danger" | "success" | "warning" | "info")
            {
                c.surface
            } else if *name == "on-primary" {
                c.primary
            } else {
                c.background
            }
        };
        writeln!(
            o,
            "| `{name}` | `{}` | `{}` | {:.1} | {:.1} |",
            hex(*dc),
            hex(*lc),
            contrast(*dc, on(&p.dark)),
            contrast(*lc, on(&p.light))
        )
        .unwrap();
    }
    writeln!(o, "\nContrast is the WCAG ratio of the colour against the surface it is read on (`on-primary` on `primary`, outlines and fills against the page).\n").unwrap();
    if let Some(m) = p.m3 {
        writeln!(o, "## Material role-pair contrast\n\nWCAG sRGB contrast, before rounding; 4.5:1 for text, 3:1 for functional outlines. Baseline values are from dodai; the role list was not checked on m3.material.io.\n\n| pair | minimum | dark | light |\n| --- | ---: | ---: | ---: |").unwrap();
        for (d, l) in material_pairs(&p.dark, &m.dark)
            .iter()
            .zip(material_pairs(&p.light, &m.light))
        {
            writeln!(
                o,
                "| {} | {:.1} | {:.3} | {:.3} |",
                d.0,
                d.3,
                contrast(d.1, d.2),
                contrast(l.1, l.2)
            )
            .unwrap();
        }
        writeln!(o).unwrap();
    }
    writeln!(o, "## Typography\n").unwrap();
    writeln!(
        o,
        "| role | font | em px | line px | tracking 1/64 px |\n| --- | --- | --- | --- | --- |"
    )
    .unwrap();
    for (role, font, m) in [
        ("title", t.fonts.title, t.text.title),
        ("body", t.fonts.body, t.text.body),
        ("caption", t.fonts.body, t.text.caption),
        ("code", t.fonts.mono, t.text.body),
    ] {
        writeln!(
            o,
            "| {role} | {} | {} | {} | {} |",
            family(font),
            m.font_size,
            m.line_height,
            m.tracking_64
        )
        .unwrap();
    }
    writeln!(
        o,
        "| icon | {} | — | {} | — |\n",
        family(t.fonts.icons),
        t.text.icon
    )
    .unwrap();
    writeln!(o, "## Spacing, shape and size\n").unwrap();
    writeln!(o, "| token | px |\n| --- | --- |").unwrap();
    for (k, n) in numbers(t).iter().filter(|(k, _)| {
        !k.starts_with("motion") && !k.starts_with("text") && k != "density/compact-padding-step"
    }) {
        writeln!(o, "| `{k}` | {n} |").unwrap();
    }
    writeln!(
        o,
        "\nIn Comfortable density a control is at least {} px tall (the smallest touch target). Compact density uses {} px controls and {} px rows, with padding reduced by {} spacing step and a {} px minimum for intrinsic interactive targets. Shadows: {}.\n",
        t.control(),
        t.compact.control_height,
        t.compact.row_height,
        t.compact.padding_step,
        t.compact.min_target,
        if t.elevation == 0 {
            "none".to_string()
        } else {
            format!("{} px blur under floating panels", t.elevation)
        }
    )
    .unwrap();
    if t.decor.flat_cards {
        writeln!(o, "Raised page cards resolve to flat with no elevation margin; floating panels keep their requested elevation style.\n").unwrap();
    }
    writeln!(o, "## Motion\n").unwrap();
    writeln!(
        o,
        "fast {} ms, normal {} ms, slow {} ms.\n",
        t.motion.fast_ms, t.motion.normal_ms, t.motion.slow_ms
    )
    .unwrap();
    writeln!(o, "## Decoration\n").unwrap();
    let d = t.decor;
    if d.frost_panels {
        writeln!(o, "Page cards blur the backdrop by {} px and raise its saturation to {} thousandths, then apply the surface tint at {} of 255 (floor {}); a 1 px directional edge at {} of 255 and a faint inner glow finish the panel. The design suggests soft colour blobs, but the host opts in to the scene; a new tree has none. Where the backdrop cannot be processed the tint is nearly solid.\n", d.frost_blur, d.frost_saturation, d.frost_tint, d.frost_floor, d.edge_light).unwrap();
    } else if d.ticks == 0
        && d.hatch == 0
        && d.dots == 0
        && !d.frame
        && d.lattice == 0
        && d.bar == 0
    {
        writeln!(o, "None: every widget is as the tokens say.\n").unwrap();
    } else {
        writeln!(
            o,
            "| piece | rule | on a glass without greys |\n| --- | --- | --- |"
        )
        .unwrap();
        if d.lattice != 0 {
            writeln!(o, "| lattice | a 1 px outline `{}` px inside the edge of a card and a dialog, in `border` mixed 80 % over the fill | kept (it is a line) |", d.lattice).unwrap();
        }
        if d.bar != 0 {
            writeln!(o, "| seal bar | a `{}` px bar in `primary` on the left edge of the chosen list row, inset a sixth of the height top and bottom | kept |", d.bar).unwrap();
        }
        if d.ticks != 0 {
            writeln!(o, "| corner ticks | `{}` px arms, {} px thick, in the four corners of a card and a dialog; the card has a quiet 1 px outline between them | kept (they are lines) |", d.ticks, t.border_width).unwrap();
        }
        if d.hatch != 0 {
            writeln!(o, "| hatch | 45 degree lines `{}` px apart in `primary` thinned to 30 % over `surface`, on the chosen list row and tab | a solid `primary` fill with `on-primary` text |", d.hatch).unwrap();
        }
        if d.dots != 0 {
            writeln!(o, "| dotted track | a solid bar to the value, then a 1 px dot every `{}` px in `border-strong` | a solid track |", d.dots).unwrap();
        }
        if d.frame {
            writeln!(o, "| frame progress | a progress with room on all four sides (taller than twice `track-height`) runs round its edge, clockwise from the top left, `track-height` thick, over a `border` track | kept (it is lines) |").unwrap();
        }
        writeln!(o).unwrap();
    }
    writeln!(o, "## Widgets\n").unwrap();
    writeln!(o, "| widget | look |\n| --- | --- |").unwrap();
    widgets(&mut o, &s.theme, &s.palette.dark);
    writeln!(
        o,
        "\nSource of the look: `crates/fusuma-ui/src/{}`.",
        match s.id {
            "cyberdeck" => "cyberdeck.rs",
            "glass" => "glass.rs",
            "material3" => "generated.rs` (no Material hooks yet), derived from `design/systems/material3.toml",
            _ => "fusuma.rs",
        }
    )
    .unwrap();
    o
}

/// The token a colour is, by its value in this mode (the first role with that colour).
fn role_of(c: Color, colors: &Colors, text: bool) -> String {
    // A text colour is one of the text roles first (`on-primary` may equal `background`).
    let mut all = roles(colors).to_vec();
    if text {
        all.sort_by_key(|(n, _)| !(n.starts_with("text") || n.starts_with("on-")));
    }
    all.iter()
        .find(|(_, v)| *v == c)
        .map_or_else(|| hex(c), |(n, _)| format!("`{n}`"))
}

/// The widget table, made by calling the theme's own hooks, so the spec says what the toolkit paints.
fn widgets(o: &mut String, t: &Theme, colors: &Colors) {
    use fusuma_ui::{ButtonState as St, ButtonVariant as Var, PanelKind};
    let r = |c| role_of(c, colors, false);
    let tx = |c| role_of(c, colors, true);
    let outline = |b: Option<Color>| {
        b.map_or_else(|| "no outline".to_owned(), |c| format!("{} outline", r(c)))
    };
    if t.hooks.button.is_none()
        && t.hooks.item.is_none()
        && t.hooks.tab.is_none()
        && t.hooks.panel.is_none()
    {
        writeln!(o, "| every widget | the tokens above, no hooks |").unwrap();
        return;
    }
    if let Some(h) = t.hooks.button {
        for (name, v) in [
            ("primary", Var::Primary),
            ("secondary", Var::Secondary),
            ("ghost", Var::Ghost),
        ] {
            for (state, st) in [
                ("idle", St::Idle),
                ("hover", St::Hovered),
                ("pressed", St::Pressed),
                ("disabled", St::Disabled),
            ] {
                let b = h(t, 0, v, st);
                writeln!(
                    o,
                    "| {name} button, {state} | {} fill, {}, {} text, radius {} |",
                    r(b.background),
                    outline(b.border),
                    tx(b.text),
                    b.radius
                )
                .unwrap();
            }
        }
    }
    if let Some(h) = t.hooks.item {
        for (sel, st, label) in [
            (true, St::Idle, "chosen"),
            (false, St::Idle, "idle"),
            (false, St::Hovered, "hover"),
            (false, St::Pressed, "pressed"),
        ] {
            let i = h(t, 0, st, sel);
            let fill = i
                .fill
                .map_or_else(|| "no fill".to_owned(), |c| format!("{} fill", r(c)));
            let hatch = if sel && t.decor.hatch != 0 {
                ", hatched"
            } else {
                ""
            };
            writeln!(
                o,
                "| list item, {label} | {fill}{hatch}, {} text |",
                tx(i.text)
            )
            .unwrap();
        }
    }
    if let Some(h) = t.hooks.tab {
        for (sel, st, label) in [
            (true, St::Idle, "chosen"),
            (false, St::Idle, "idle"),
            (false, St::Hovered, "hover"),
        ] {
            let i = h(t, 0, st, sel);
            let fill = i
                .fill
                .map_or_else(|| "no fill".to_owned(), |c| format!("{} fill", r(c)));
            let hatch = if sel && t.decor.hatch != 0 {
                ", hatched"
            } else {
                ""
            };
            let bar = i
                .indicator
                .map_or_else(String::new, |c| format!(", {} bar under it", r(c)));
            writeln!(
                o,
                "| tab, {label} | {fill}{hatch}, {} text{bar} |",
                tx(i.text)
            )
            .unwrap();
        }
    }
    if let Some(h) = t.hooks.panel {
        for (name, k) in [
            ("dialog", PanelKind::Dialog),
            ("menu", PanelKind::Menu),
            ("toast", PanelKind::Toast),
        ] {
            let p = h(t, 0, k);
            let shadow = if p.shadow.is_some() {
                "soft shadow"
            } else {
                "no shadow"
            };
            let ticks = if t.decor.ticks != 0 && k != PanelKind::Toast {
                ", corner ticks"
            } else {
                ""
            };
            writeln!(
                o,
                "| {name} | {} fill, {}, radius {}, {shadow}{ticks} |",
                r(p.fill),
                outline(p.border),
                p.radius
            )
            .unwrap();
        }
    }
}

/// Every generated file, as (path under the repository root, text).
fn files() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for s in systems() {
        out.push((
            format!("design/tokens/{}/{}.tokens.json", s.id, s.id),
            tokens(&s.theme, &s.palette.dark, s.palette.m3.map(|m| &m.dark)),
        ));
        out.push((
            format!("design/tokens/{}/{}-light.tokens.json", s.id, s.id),
            tokens(&s.theme, &s.palette.light, s.palette.m3.map(|m| &m.light)),
        ));
        out.push((format!("design/spec/{}.md", s.id), spec(&s)));
    }
    // Every palette, colours only: a collection of its own with a dark and a light mode.
    for p in Palette::ALL {
        let n = p.name;
        out.push((
            format!("design/palettes/{n}/{n}.tokens.json"),
            palette_tokens(&p.dark, p.m3.map(|m| &m.dark)),
        ));
        out.push((
            format!("design/palettes/{n}/{n}-light.tokens.json"),
            palette_tokens(&p.light, p.m3.map(|m| &m.light)),
        ));
    }
    out
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

// The 23 baseline roles, copied independently from dodai's two material token files.
const MATERIAL_BASELINE: &str = "\
primary-container 4f378b eaddff\non-primary-container eaddff 21005d\nsecondary ccc2dc 625b71\non-secondary 332d41 ffffff\nsecondary-container 4a4458 e8def8\non-secondary-container e8def8 1d192b\ntertiary efb8c8 7d5260\non-tertiary 492532 ffffff\ntertiary-container 633b48 ffd8e4\non-tertiary-container ffd8e4 31111d\non-error 601410 ffffff\nerror-container 8c1d18 f9dedc\non-error-container f9dedc 410e0b\ninverse-surface e6e0e9 322f35\ninverse-on-surface 322f35 f5eff7\ninverse-primary 6750a4 d0bcff\nsurface-dim 141218 ded8e1\nsurface-bright 3b383e fef7ff\nsurface-container-lowest 0f0d13 ffffff\nsurface-container-low 1d1b20 f7f2fa\nsurface-container 211f26 f3edf7\nsurface-container-high 2b2930 ece6f0\nsurface-container-highest 36343b e6e0e9";

#[test]
fn material_roles_equal_dodai_baseline_in_both_modes() {
    let pair = Palette::MATERIAL3.m3.unwrap();
    let dark = m3_roles(&pair.dark);
    let light = m3_roles(&pair.light);
    let rows: Vec<_> = MATERIAL_BASELINE.lines().collect();
    assert_eq!(rows.len(), 23);
    for (i, row) in rows.iter().enumerate() {
        let fields: Vec<_> = row.split_whitespace().collect();
        assert_eq!(fields.len(), 3);
        assert_eq!(dark[i].0, fields[0]);
        assert_eq!(light[i].0, fields[0]);
        assert_eq!(
            hex(dark[i].1),
            format!("#{}", fields[1]),
            "{} dark",
            fields[0]
        );
        assert_eq!(
            hex(light[i].1),
            format!("#{}", fields[2]),
            "{} light",
            fields[0]
        );
    }
    // All sixteen existing roles too; the three Fusuma-only status colours deliberately differ from dodai.
    let colors = "\
background 141218 fef7ff\nsurface 1d1b20 f7f2fa\nsurface-raised 2b2930 ece6f0\nborder 49454f cac4d0\nborder-strong 938f99 79747e\ntext e6e0e9 1d1b20\ntext-muted cac4d0 49454f\ntext-disabled 79747e 938f99\nprimary d0bcff 6750a4\nprimary-hover e0d2ff 5b4599\nprimary-active ab9ad1 5b4690\non-primary 381e72 ffffff\ndanger f2b8b5 b3261e\nsuccess 5ac576 007d37\nwarning f0b135 8e6402\ninfo 61b0fe 006ebe";
    for (i, row) in colors.lines().enumerate() {
        let fields: Vec<_> = row.split_whitespace().collect();
        let dark = roles(&Palette::MATERIAL3.dark)[i];
        let light = roles(&Palette::MATERIAL3.light)[i];
        assert_eq!(dark.0, fields[0]);
        assert_eq!(light.0, fields[0]);
        assert_eq!(hex(dark.1), format!("#{}", fields[1]), "{} dark", fields[0]);
        assert_eq!(
            hex(light.1),
            format!("#{}", fields[2]),
            "{} light",
            fields[0]
        );
    }
    assert_eq!(
        Palette::MATERIAL3.with_accent(&Palette::MATERIAL3.accent()),
        Palette::MATERIAL3
    );
    assert!(
        Palette::ALL
            .iter()
            .filter(|p| p.name != "material3")
            .all(|p| p.m3.is_none())
    );
    assert!(
        Palette::MATERIAL3
            .with_accent(&Palette::FUSUMA.accent())
            .m3
            .is_none()
    );
}

#[test]
fn regression_material_roles_do_not_make_every_input_large() {
    use fusuma_ui::{INPUT_CAP, Input};
    // The independent palette bound catches inline M3 roles even with long-text, whose text payload is larger.
    assert!(core::mem::size_of::<Palette>() <= 152);
    assert!(core::mem::size_of::<Input>() <= 160.max(INPUT_CAP + 8));
    let input = Input::Palette(Palette::MATERIAL3);
    let Input::Palette(p) = input else {
        panic!("expected palette input")
    };
    assert_eq!(p, Palette::MATERIAL3);
    assert_eq!(p.m3.unwrap().dark, Palette::MATERIAL3.m3.unwrap().dark);
}

#[test]
fn derived_surface_steps_reproduce_existing_exports() {
    for c in [Palette::FUSUMA.dark, Palette::FUSUMA.light] {
        let m = M3Roles::derive(&c);
        let existing = derived(&c);
        for (name, value) in m3_roles(&m)
            .into_iter()
            .filter(|(n, _)| n.starts_with("surface-container"))
        {
            assert_eq!(
                existing.iter().find(|(n, _)| *n == name).unwrap().1,
                value,
                "{name}"
            );
        }
        assert_eq!(m.secondary, c.text_muted);
        assert_eq!(m.tertiary, c.info);
        assert_eq!(
            m.primary_container,
            fusuma_ui::mix(c.surface, c.primary, 200)
        );
    }
}

#[test]
fn material_role_pairs_meet_contrast() {
    let p = Palette::MATERIAL3;
    let m = p.m3.unwrap();
    for (mode, c, r) in [("dark", p.dark, m.dark), ("light", p.light, m.light)] {
        for (name, foreground, background, minimum) in material_pairs(&c, &r) {
            let ratio = contrast(foreground, background);
            assert!(ratio >= minimum, "{mode} {name}: {ratio:.4} < {minimum}");
        }
    }
}

#[test]
fn the_design_files_are_what_the_theme_says() {
    let write = std::env::var("FUSUMA_DESIGN_WRITE").is_ok();
    let mut stale = Vec::new();
    for (path, text) in files() {
        let full = root().join(&path);
        // The palettes are the source: the Rust is made from them (`nu scripts/design.nu generate`), never the other way.
        let source = path.starts_with("design/palettes/");
        if write && !source {
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(&full, &text).unwrap();
        } else if std::fs::read_to_string(&full).ok().as_deref() != Some(text.as_str()) {
            stale.push(path);
        }
    }
    assert!(
        stale.is_empty(),
        "stale design files. A palette file (design/palettes) or design/systems/*.toml is the source: run `nu scripts/design.nu generate` for the Rust. The \
         others are made from the theme: run `nu scripts/design.nu tokens`: {stale:?}"
    );
}

#[test]
fn every_palette_has_its_colour_tokens_in_both_modes() {
    let all = files();
    for p in Palette::ALL {
        for suffix in [".tokens.json", "-light.tokens.json"] {
            let path = format!("design/palettes/{0}/{0}{suffix}", p.name);
            let text = &all.iter().find(|(f, _)| *f == path).expect(&path).1;
            let expected = 16 + p.m3.map_or(0, |_| 23);
            assert_eq!(
                text.matches("\"$type\":\"color\"").count(),
                expected,
                "{path}"
            );
        }
    }
}

#[test]
fn the_tokens_are_valid_and_carry_every_role_and_number() {
    for s in systems() {
        let t = tokens(&s.theme, &s.palette.dark, s.palette.m3.map(|m| &m.dark));
        // 16 roles, the roles under other names, and a fill, an outline and a text colour for each of the 3 buttons in 4
        // states and a fill and a text colour for each of the 4 list rows.
        let colors = 16 + derived(&s.palette.dark).len() + 19 + 3 * 4 * 3 + 4 * 2;
        assert_eq!(t.matches("\"$type\":\"color\"").count(), colors, "{}", s.id);
        assert!(t.contains("\"ticks\":{\"$type\":\"number\",\"$value\":"));
        if s.id == "glass" {
            assert!(t.contains("\"frost-saturation\":{\"$type\":\"number\",\"$value\":1400}"));
            assert!(t.contains("\"backdrop\":{\"$type\":\"string\",\"$value\":\"blobs\"}"));
        }
        assert_eq!(
            t.matches('{').count(),
            t.matches('}').count(),
            "braces balance"
        );
    }
    // The two modes of a system differ in colour only.
    let c = Theme::CYBERDECK;
    let strip = |s: String| s.split("\"space\"").nth(1).unwrap().to_string();
    assert_eq!(
        strip(tokens(&c, &Palette::CYBERDECK.dark, None)),
        strip(tokens(&c, &Palette::CYBERDECK.light, None))
    );
    assert_ne!(
        tokens(&c, &Palette::CYBERDECK.dark, None),
        tokens(&c, &Palette::CYBERDECK.light, None)
    );
}

/// A flat Fusuma card has no edge or sheet; a floating panel has sheets, and a chosen row has the seal bar.
#[test]
fn regression_fusuma_flat_card_floating_sheets_and_seal() {
    use fusuma_render::{Probe, Rect, Renderer};
    use fusuma_ui::{Elevation, ElevationStyle, Style, Tree};
    let t = Theme::FUSUMA;
    let c = t.colors;
    let d = t.decor;
    let mut tree = Tree::<8>::new();
    let root = tree.column(None, Style::new().padding(8)).unwrap();
    let card = tree.card(Some(root), Style::new().padding(12)).unwrap();
    tree.label(Some(card), "x", fusuma_ui::TextRole::Body)
        .unwrap();
    let mut s = sumie::new(120, 80).unwrap();
    tree.update(&s, &t, Rect::new(0, 0, 120, 80));
    s.clear(c.background).unwrap();
    tree.paint(&mut s, &t).unwrap();
    let r = tree.rect(card).unwrap();
    let mid = r.y + (r.h / 2) as i32;
    // The card is a surface step, without an outline or a sheet below it.
    assert_eq!(s.pixel(r.x, mid), Some(c.surface_raised), "no outline");
    assert_eq!(
        s.pixel(r.x + (r.w / 2) as i32, r.bottom()),
        Some(c.background),
        "no sheet"
    );
    assert_eq!(s.pixel(r.x + 1, mid), Some(c.surface_raised));
    assert_eq!(s.pixel(r.x + 4, mid), Some(c.surface_raised), "no lattice");

    // Raised page boxes are flat; floating Lifted boxes show sheets unless Off suppresses them.
    for (level, style, sheet) in [
        (Elevation::Raised, ElevationStyle::Sheets, false),
        (Elevation::Raised, ElevationStyle::Off, false),
        (Elevation::Lifted, ElevationStyle::Sheets, true),
        (Elevation::Lifted, ElevationStyle::Off, false),
    ] {
        let t = Theme {
            elevation_style: style,
            ..Theme::FUSUMA
        };
        let mut tree = Tree::<8>::new();
        let root = tree.column(None, Style::new().padding(8)).unwrap();
        let lifted = tree
            .column(
                Some(root),
                Style::new()
                    .padding(12)
                    .background(fusuma_ui::Surface::Surface)
                    .elevation(level),
            )
            .unwrap();
        tree.label(Some(lifted), "x", fusuma_ui::TextRole::Body)
            .unwrap();
        let mut s = sumie::new(120, 100).unwrap();
        tree.update(&s, &t, Rect::new(0, 0, 120, 100));
        s.clear(c.background).unwrap();
        tree.paint(&mut s, &t).unwrap();
        let r = tree.rect(lifted).unwrap();
        // The body ends `margin` above the bottom of its place; the first sheet is the row under it.
        let effective = Theme::resolve_elevation(level, false, t.decor.flat_cards);
        let body_bottom = r.y + r.h as i32 - effective.margin() as i32;
        let x = r.x + (r.w / 2) as i32;
        assert_eq!(
            s.pixel(x, body_bottom) != Some(c.background),
            sheet,
            "{level:?} {style:?}"
        );
    }

    // The chosen row: a bar `bar` px wide in the main action's colour on its left edge.
    let mut tree = Tree::<8>::new();
    let row = tree.list_item(None, "", true).unwrap();
    let mut s = sumie::new(160, 60).unwrap();
    tree.update(&s, &t, Rect::new(0, 0, 160, 60));
    s.clear(c.background).unwrap();
    tree.paint(&mut s, &t).unwrap();
    let r = tree.rect(row).unwrap();
    let y = r.y + (r.h / 2) as i32;
    let width = (r.x..r.right())
        .take_while(|&x| s.pixel(x, y) == Some(c.primary))
        .count();
    assert_eq!(width as u32, d.bar);
}

/// The drawing against the numbers the spec and the tokens give: the corner ticks, the hatch and the dotted track are as
/// long and as far apart as `decor` says, on the real renderer.
#[test]
fn the_pixels_are_what_the_spec_says() {
    use fusuma_render::{Probe, Rect, Renderer};
    use fusuma_ui::{Style, Tree};
    let t = Theme::CYBERDECK;
    let c = t.colors;
    let d = t.decor;
    let mut tree = Tree::<8>::new();
    let card = tree
        .column(
            None,
            Style::new()
                .padding(10)
                .background(fusuma_ui::Surface::Surface),
        )
        .unwrap();
    tree.label(Some(card), "x", fusuma_ui::TextRole::Body)
        .unwrap();
    let mut s = sumie::new(120, 80).unwrap();
    tree.update(&s, &t, Rect::new(0, 0, 120, 80));
    s.clear(c.background).unwrap();
    tree.paint(&mut s, &t).unwrap();
    let r = tree.rect(card).unwrap();
    let arm = d.ticks as i32;
    // The tick is `ticks` px long from each corner, then the quiet outline.
    assert_eq!(s.pixel(r.x + arm - 1, r.y), Some(c.border_strong));
    assert_eq!(s.pixel(r.x + arm, r.y), Some(c.border));
    assert_eq!(s.pixel(r.x, r.y + arm - 1), Some(c.border_strong));
    assert_eq!(s.pixel(r.x, r.y + arm), Some(c.border));

    // The chosen row: the hatch lines `hatch` px apart along a horizontal scan.
    let mut tree = Tree::<8>::new();
    let row = tree.list_item(None, "", true).unwrap();
    let mut s = sumie::new(160, 60).unwrap();
    tree.update(&s, &t, Rect::new(0, 0, 160, 60));
    s.clear(c.background).unwrap();
    tree.paint(&mut s, &t).unwrap();
    let r = tree.rect(row).unwrap();
    let y = r.y + (r.h / 2) as i32;
    let hatch = d.hatch as i32;
    let hits = |x| s.pixel(x, y).is_some_and(|p| p != c.surface);
    assert!((r.x..r.right()).any(hits), "the chosen row is hatched");
    for x in r.x..r.right() - hatch {
        assert_eq!(s.pixel(x, y), s.pixel(x + hatch, y), "hatch period at {x}");
    }
    let finer =
        (1..hatch).any(|k| (r.x..r.right() - k).all(|x| s.pixel(x, y) == s.pixel(x + k, y)));
    assert!(!finer, "no period shorter than the hatch step");

    // The track after the value is a dot every `dots` px.
    let mut tree = Tree::<8>::new();
    let root = tree
        .column(
            None,
            Style::new()
                .padding(4)
                .align(fusuma_ui::CrossAlign::Stretch),
        )
        .unwrap();
    let bar = tree.progress_bar(Some(root), 250).unwrap();
    let mut s = sumie::new(160, 30).unwrap();
    tree.update(&s, &t, Rect::new(0, 0, 160, 30));
    s.clear(c.background).unwrap();
    tree.paint(&mut s, &t).unwrap();
    let r = tree.rect(bar).unwrap();
    let dots = d.dots as i32;
    let from = r.x + (r.w / 4) as i32 + 8;
    let y = (r.y..r.bottom())
        .find(|&y| (from..r.right()).any(|x| s.pixel(x, y) == Some(c.border_strong)))
        .expect("a row with dots");
    let on: Vec<i32> = (from..r.right())
        .filter(|&x| s.pixel(x, y) == Some(c.border_strong))
        .collect();
    assert!(on.len() > 10, "{on:?}");
    assert!(
        on.windows(2).all(|w| w[1] - w[0] == dots),
        "dots {dots} px apart: {on:?}"
    );
    // The solid part is the primary colour.
    assert_eq!(
        s.pixel(
            r.x + 4,
            (r.y..r.bottom())
                .find(|&y| s.pixel(r.x + 4, y) == Some(c.primary))
                .unwrap()
        ),
        Some(c.primary)
    );
}

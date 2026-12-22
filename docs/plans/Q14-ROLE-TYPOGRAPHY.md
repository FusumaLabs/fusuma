# Q14 role typography

The authoritative values for the named designs are `design/systems/*.toml`. Each
text role has a font em in integer pixels, a separate line height, and
nonnegative tracking in 1/64 pixels; icon size remains the side of a square.
`nu scripts/design.nu generate` writes the Rust constants. `Theme::DARK`,
`Theme::LIGHT`, `Theme::default()` and `Fonts::DEFAULT` use the generated
Fusuma typography instead of a separately maintained scale. The existing
Fusuma design explicitly chooses caption 12 and a Bold title. Other design
systems, cell text, colors, and hooks remain distinct.

The initial em values round the existing runtime text engine's legacy formula
`line_height * 100 / 121` to the nearest whole pixel. For Fusuma, 12/15/20 px
lines use 10/12/17 px em. This is **not pixel-identical** to the old fractional
9.917/12.397/16.529 px em. Default/DARK/LIGHT also change from the previous
10 px caption and Semibold title to the design's 12 px caption and Bold title.
Tracking starts at zero; it is not a new opt-in. DPI and accessibility scaling
scale em, line height, and tracking together, rounding and saturating. Code
uses body metrics with the mono font; icons use the square path.

`TextSizes` contains `RoleMetrics` directly: callers changing a role set its
font size, line height and tracking together. This intentionally replaces
numeric `text.caption`, `text.body` and `text.title` values; there is no second
legacy typography configuration to drift from the roles. The design tokens
and written specs expose em and tracking as well as line height.

## Verification boundary

The source candidate must be integrated with Q12's `TextStyle::typography`
contract and caller migration before compiling. Its added Rust and Nushell
fixtures, generated artifacts, no-std/bitmap behavior, paint, selection, DPI,
and actual presentation remain to be verified in the parent-owned batch.
Q11 ink clipping and damage tracking are separate and are not solved here.

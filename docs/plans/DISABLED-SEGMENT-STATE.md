# Disabled selected segment state

A selected segment keeps its selected sheet and outline when disabled; it keeps
the disabled text color and is not activatable. A design that already provides
a disabled-selected fill retains that fill. An unselected disabled segment is
unchanged. This is a paint-only change; selection and accessibility semantics
remain those of the existing list item.

The focused production regression exercises every registered design in both
palette modes, selected/disabled semantics and rejected activation, disabled
text, and a comparison with deselected pixels. The extracted pure style helper
was checked separately with Rust 1.90 and compiled control mutants. Cargo and
the focused production regression still need an integrated run on the candidate.

Visual acceptance remains open: render disabled selected and disabled unselected
segments alongside enabled states in a tonal design and a hard-edged design,
light and dark, at default size, tuning extremes, and narrow widths. Inspect
outline contrast and text legibility on the actual parent surfaces; these code
checks are not screenshots, a contrast audit, or assistive-technology testing.

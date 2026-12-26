# Q21: a counter below a disjoint toast

`steady_disjoint_toast_keeps_counter_damage_local_but_exit_damages_toast`
adds a real-font RGBA retained-frame regression on a 1600 × 1200 surface at
150% theme scale. A title has visible overhang, a toast has completed its
entrance and is disjoint from the title and counter, and a fixed-width counter
changes from `12` to `21`. The damage is exactly the counter rectangle and the
retained frame matches a freshly invalidated frame pixel-for-pixel.

The negative control starts the toast exit. It requires local damage to touch
the toast, every actual changed pixel to fall within the reported rectangles,
and the retained frame to match a fresh frame. This observes the default theme's
panel, alpha, slide and shadow together, not a separately measured shadow
union. It does not show behavior for hosted surfaces, scroll ancestors,
nonrectangular clips, offscreen elements, custom shadows or failed partial
renders. Those remain governed by their existing conservative paths and their
own tests; no production guard was relaxed here.

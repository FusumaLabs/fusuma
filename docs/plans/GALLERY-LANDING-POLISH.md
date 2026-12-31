# Landing page preference layout control

The gallery landing page keeps its existing typography, colours and spacing tokens. Preference labels sit above the segmented control on compact screens; on wide screens they share a fixed, token-derived label column. The section buttons name their destinations rather than all saying “Open”. This is a gallery composition change, not a component or theme change.

## Checks still required

The associated geometry and semantics tests are source-level candidates until run. Run the named `landing_preferences_stack_on_compact_and_align_on_wide` and `the_app_opens_on_the_landing_page_and_its_cards_open_the_sections` gallery library tests, the `frames` integration test, and scoped strict Clippy. The named geometry test covers phone widths 320, 350, 390 and 600, and a 1024-pixel desktop, checks each choice remains within its segmented container and verifies its existing semantic name. The existing all-page frame test checks sideways overflow. None substitutes for visual inspection or input testing.

For visual acceptance, render the landing page in both Fusuma and hard-edged Cyberdeck, light and dark, at narrow and wide sizes, including 320 and 1024 pixels. Inspect aligned wide labels, compact spacing, wrapping, text clipping, and the section buttons. Repeat at minimum and maximum shape settings, keyboard through all preference choices and section buttons, and check focus visibility and screen-reader output. The 128-pixel Micro watch uses the separate watch home, not this landing page; verify that path independently if it changes. Record the exact source SHA, configuration and images. Do not claim visual, accessibility, or device acceptance without performing those checks.

Individual segmented choice names (for example “Off” and “On”) are preserved, but this page composition does not add an accessible group-label association. The visible “Animate” and “Patterns” labels are therefore not proven to be announced with those choices; screen-reader testing and a separately scoped component-level naming solution remain open.

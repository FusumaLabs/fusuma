# Maintenance advisories in the Fusuma lockfile

Astra's audit at `8e39c58f` found four maintenance warnings, not four known exploitable vulnerabilities. The locked reverse dependency graph (`cargo tree --locked --workspace --all-features --target all -i NAME -e normal,build`) gives two paths to maintain:

| Package | Exposure | Follow-up |
| --- | --- | --- |
| `ttf-parser 0.25.1` | Build-time in `fusuma-fonts`, both directly and through optional atlas generation (`ab_glyph → owned_ttf_parser`). | Evaluate a supported parser together with the atlas dependency. Compare the generated font/atlas data and embedded footprint before changing the lock; replacing the direct dependency alone would leave the transitive copy. |
| `zbus_names 4.3.5`, `zvariant 5.15.1` | Native Unix accessibility stack: the optional desktop `accessibility` feature reaches `accesskit_winit → accesskit_unix → atspi/zbus`. This includes the D-Bus runtime path and host build dependencies. | Check upstream AccessKit/AT-SPI for a supported dependency line, then qualify actual accessibility on Linux. Do not remove the feature or force an incompatible D-Bus stack to clear a maintenance warning. |
| `zvariant_derive 5.15.1` | Build-time proc macro used by `zvariant`; it supplies derives for the runtime types but is not shipped as runtime parser code. | Move with the matching `zvariant` version through the same upstream dependency path. |

No dependency was upgraded solely to suppress these warnings. Recheck advisories and reverse paths after the next lockfile update.

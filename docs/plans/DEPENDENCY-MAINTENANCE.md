# Maintenance advisories in the Fusuma lockfile

The 5.15.2 runtime remains on the same optional Linux AT-SPI path; the derive macro remains 5.15.1. The separate D-Bus deadlock advisory RUSTSEC-2026-0752 is addressed by zbus 5.19.3, not an exception.

Astra's audit at `8e39c58f` found four maintenance warnings, not four known exploitable vulnerabilities. The locked reverse dependency graph (`cargo tree --locked --workspace --all-features --target all -i NAME -e normal,build`) gives two paths to maintain:

| Package | Exposure | Follow-up |
| --- | --- | --- |
| `ttf-parser 0.25.1` | Build-time in `fusuma-fonts`, both directly and through optional atlas generation (`ab_glyph → owned_ttf_parser`). | Evaluate a supported parser together with the atlas dependency. Compare the generated font/atlas data and embedded footprint before changing the lock; replacing the direct dependency alone would leave the transitive copy. |
| `zbus_names 4.3.5`, `zvariant 5.15.2` | Native Unix accessibility stack: the optional desktop `accessibility` feature reaches `accesskit_winit → accesskit_unix → atspi/zbus`. This includes the D-Bus runtime path and host build dependencies. | Check upstream AccessKit/AT-SPI for a supported dependency line, then qualify actual accessibility on Linux. Do not remove the feature or force an incompatible D-Bus stack to clear a maintenance warning. |
| `zvariant_derive 5.15.1` | Build-time proc macro used by `zvariant`; it supplies derives for the runtime types but is not shipped as runtime parser code. | Move with the matching `zvariant` version through the same upstream dependency path. |

No dependency was upgraded solely to suppress these warnings. Recheck advisories and reverse paths after the next lockfile update.

## Drift guard

The Security workflows on GitHub and Gitea retain the full `cargo audit` and
`cargo deny check` gates. After audit refreshes its advisory database,
`nu scripts/ci/dependency_maintenance.nu` reads `cargo audit --no-fetch --format
json` and requires no vulnerabilities and an exact match against the reviewed
IDs, package names, versions and warning kinds in
`scripts/ci/dependency_maintenance.toml`. It also requires cargo-audit's ignore
list to remain empty and cargo-deny's reviewed ignore IDs to match, each with a
reason. Unexpected warnings, changed or removed warnings, missing advisories,
version drift, duplicate records and new unreviewed exceptions fail closed.
The workflow triggers on changes to the guard and its inventory. Locally the
same command uses the existing advisory database; it never fetches it. A stale
database can still yield stale results: the normal scheduled audit must refresh.

When a dependency or advisory changes, investigate exposure and reverse paths,
then review this table, the inventory and `deny.toml` together; do not edit the
inventory merely to silence a new warning. This is a maintenance-debt inventory,
not an assertion of exploitability, a replacement for vulnerability audit, or
proof that the optional accessibility path or generated font assets work.

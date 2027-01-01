# Design export tooling

This private Bun project is only for generating and verifying the OpenPencil `.fig` artifact. It is not a Fusuma runtime dependency. Rust token/spec checks do not use it.

From the repository root:

```sh
bun install --cwd design/tooling --frozen-lockfile --ignore-scripts
nu scripts/design.nu build
nu scripts/design.nu verify
```

OpenPencil CLI is pinned at 0.19.0. The Vue overrides keep the export dependency tree on 3.5.48 because npm returned 404 for the 3.5.49 compiler and server-renderer archives. Update the manifest and lock together and run both export commands before changing those pins.

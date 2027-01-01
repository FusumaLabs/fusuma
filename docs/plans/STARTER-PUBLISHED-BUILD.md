# Published starter build: isolated offline development command

`scripts/ci/starter_published_build.nu` is a development-side runner for an **unmodified generated Linux Wayland starter**, not a general Tectum builder. It checks the starter's exact manifest pins and lock inventory with `starter_lock_guard.nu`, copies the supplied manifest, lock, and `main.rs` into a fresh output directory, and runs an explicit target build with `--locked --offline`. The process environment is reset; Cargo runs with the copied project as its working directory (Cargo discovers ancestor configuration from the working directory), a separate new HOME, caller-selected Cargo and rustup homes, explicit compiler, and an isolated fresh target. Ancestor `.cargo` directories and both Cargo-home config names are rejected. Only one Cargo JSON bin artifact with the expected name and copied source path, inside the target and resolving there, is accepted. Source, lock, manifest, selected tool executable hashes and config conditions are rechecked before a success receipt. The executable is **not run**.

The command requires an independently approved version and complete inventory, with an absolute path for each input:

```json
{"version":"0.4.0","allowed":[{"name":"fusuma","version":"0.4.0","checksum":"<independently-reviewed-sha256>"},{"name":"fusuma-platform-desktop","version":"0.4.0","checksum":"<independently-reviewed-sha256>"}],"manifest":"/absolute/starter/Cargo.toml","lock":"/absolute/starter/Cargo.lock","source":"/absolute/starter/src/main.rs"}
```

This abbreviated inventory is illustrative, not runnable; include every selected Fusuma-family package and real checksums from independently reviewed **published** index/archive evidence. Then, only after authorizing a build and supplying exact offline cached inputs:

```text
nu scripts/ci/starter_published_build.nu /absolute/spec.json /absolute/fresh-output /absolute/cargo-home /absolute/rustup-home /absolute/cargo /absolute/rustc --target x86_64-unknown-linux-gnu
```

The command intentionally rejects any ancestor `.cargo` directory, even one containing only benign files; use a clean controlled parent. A pre-existing output is rejected. Failure can leave a partial output directory with logs, never a success receipt. `receipt.json` records `starter-offline-build-only`, the checked inventory and input hashes, executable and Cargo JSON hashes, the exact command, tool paths, versions and executable hashes. Cargo JSON and stderr are retained in the output directory.

**Trust boundaries:** supplied checksums and a local cache do not prove publication, authenticate registry archives or verify every transitive dependency. Cargo or rustc may be proxies; their hashes and reported versions do not authenticate the effective toolchain, linker, system libraries, host, PATH tools or compiled output. Source can reference other files, and no sandbox or protection against concurrent malicious filesystem changes is provided. Pre/post checks do not prove no mid-build swap. The supplied `main.rs` is hashed but is not proven to be generated code. The receipt is not a signature, application execution, ABI, device, release, or Tectum qualification. The Tectum guard remains a separate snapshot-only check; this command must not be used to claim Tectum was built. No network, Cargo build, publication, or actual published-dependency starter execution was performed while developing this command: only synthetic fake-Cargo controls were run.

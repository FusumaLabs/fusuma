# fusuma-doctor

`fusuma-doctor` checks selected local tool and path prerequisites and says what is missing. Finding them does **not** prove a build, simulator, device, signing setup, or platform integration works.
It is a command-line tool and a library; it has no cargo features.

```toml
fusuma-doctor = "0.3"
```

Run the tool:

```text
cargo install fusuma-doctor --version 0.3
fusuma-doctor              # everything; only the Rust toolchain and the desktop fail the run
fusuma-doctor core android          # Rust plus Android showcase APK prerequisites
fusuma-doctor core ios              # Rust plus iOS simulator prerequisites (macOS only)
fusuma-doctor core linux-phone      # native Linux showcase prerequisites
fusuma-doctor core ubuntu-touch     # Clickable prerequisites for the confined showcase
fusuma-doctor core android --json   # machine-readable, includes explicit unverified flags
fusuma-doctor --list
```

Areas: `core`, `desktop` (Windows, macOS, Linux), `web`, `android`, `ios`, `linux-phone` (native postmarketOS, Phosh, Plasma Mobile, Sxmo and PureOS), `librem5-phosh-session` (local PureOS/Librem 5/Phosh host indicators), `ubuntu-touch` (confined Lomiri Click showcase), `esp`, `embedded`, and `contributing`. Name every area you need: selecting a target does **not** implicitly select `core`. `fusuma-doctor librem5-phosh-session` requires a PureOS `/etc/os-release` ID, a recognized exact device-tree model (`Purism Librem 5`, `Purism Librem 5r4`, `Purism Librem 5r6`, or `Librem 5`), Phosh/Wayland environment values with a local Wayland socket, and an aarch64 Doctor executable. Unknown model strings and other Doctor executable architectures fail closed. The executable architecture is not a kernel, physical hardware or application package ABI check; a 32-bit Doctor on a 64-bit phone will fail. These are host-reported, unauthenticated indicators, not proof of device execution, usability, accessibility, or acceptance. Select `linux-phone` separately for build tools. A missing required check or an explicitly selected unsupported host returns exit code 1; an unknown area returns 2. Optional checks produce warnings. Ordinary checks and `fix` without `--yes` do not install anything; `fix --yes` is a separate, explicitly mutating command.

Android SDK directory checks do not inspect SDK contents, a working NDK, signing tools or emulator availability. iOS checks do not inspect the installed Xcode SDK, simulator runtime, certificates or provisioning profile. Linux phone checks do not verify compositor, on-screen keyboard, session, cross-linker, graphics or device. Ubuntu Touch checks do not establish Docker daemon access, Focal SDK/cache, Click confinement or a working app. JSON `scope`, `build_verified`, `runtime_verified` and `device_verified` make that distinction explicit; a `ready` area is only a prerequisite-presence result. Run real builds and emulator/device acceptance independently.

The checks are data: `checks.toml`. Add your own areas with `--checks my.toml`. As a library, `examine(&checks, &probe, &[])`
takes a `Probe`, so the rules are tested against a made-up machine.

## Licence

MIT.

## Project target defaults

To check a project's chosen targets without repeating them on every invocation, create `.fusuma/targets.toml` in the current directory:

```toml
targets = ["core", "android", "ios"]
```

The optional user default is `$XDG_CONFIG_HOME/fusuma/targets.toml` (or `~/.config/fusuma/targets.toml`; on Windows, `%APPDATA%/fusuma/targets.toml`). Each file replaces the preceding list: **user → project → explicit command areas**. With no files or named areas, the existing all-area report and its default enforcement are unchanged. `--list` lists areas independently of target defaults. `--checks` areas are available to the configuration too. The file is read-only and its targets must be nonempty, unique, and known; invalid files are errors, even when a command overrides them. An explicitly selected target unsupported on the current host fails. Schema for editors: [`targets.schema.json`](targets.schema.json).

Choosing a target expresses project intent. It does **not** certify implementation, a successful build, simulator, or device acceptance; JSON readiness remains prerequisite presence only. Project discovery does not search parent directories: run doctor from the project root.

### Android snapshot identity check

`fusuma-doctor android-device [--serial EXACT]` reads a caller-supplied, successful **`adb devices -l` stdout snapshot** from stdin. Capture it locally with an approved adb command, confirm that command succeeded, then pass the file via stdin. With no selector, multiple listed transports—including offline or unauthorized ones—are ambiguous. With a selector, matching is exact. Missing, malformed, duplicate or unrecognized entries fail closed; offline, unauthorized and host USB-permission states include next steps. Output never includes serials or listing metadata. Exit 0 means only that the selected snapshot entry said `device`, not that its ABI, model, execution or real hardware was verified. The listing can become stale; revalidate before a separately authorized install. This check neither invokes adb nor reads a device, launches an app, boots, installs, or modifies anything. It is separate from the `android` prerequisite area and does not report JSON.

### Linux Wayland starter (experimental)

`fusuma-doctor scaffold-linux PATH --package pocket-notes --app-id org.example.PocketNotes --title "Pocket Notes"` creates a **new** directory with an editable Rust application, Cargo manifest pinned to published Fusuma 0.4.0, matching Wayland app ID and desktop entry, a `linux-wayland` metadata profile, Doctor target defaults and build instructions. It never fetches, builds, installs, signs or overwrites; the parent directory must exist. If an I/O failure interrupts creation, the incomplete new directory is left for inspection. Package names are conservative lowercase ASCII; the app ID uses at least three ASCII identifier components, and titles use ASCII letters, numbers, spaces, hyphens and underscores. `fusuma.project.toml` is descriptive starter metadata, not an implemented project resolver.

To inspect a reproducible command shape after independently generating and reviewing the lockfile, run `fusuma-doctor plan-linux PATH --target aarch64-unknown-linux-gnu --target-dir /absolute/path/to/new-target`. It accepts the unmodified generated profile and manifest only, validates the project and source files and requires a regular `Cargo.lock` plus a previously nonexistent target directory with an existing parent. It prints an explicit locked/offline Cargo build and target-qualified artifact path, then a separate run command; it **does not execute either**. The target must be `aarch64-unknown-linux-gnu` or `x86_64-unknown-linux-gnu`. The output is shell-quoted for POSIX shells. Existing artifacts are never used as evidence; recheck the fresh target path immediately before executing the printed build. A lockfile's presence is not lock-graph validation, the profile ID is not a binary inspection, and the plan does not inspect Cargo config, toolchain, linker, ABI, Wayland session, actual package bytes or device. A compatible build host and matching runtime host are your responsibility. Changed manifests must be reviewed and built manually. Record input and output hashes independently.

The starter uses the desktop host as a Wayland application, not the confined Ubuntu Touch host. An actual independent downstream build, shell session, input, accessibility and device acceptance remain separate checks; the generated project has no lockfile until the user generates and reviews one. It deliberately does not claim support for every phone profile.

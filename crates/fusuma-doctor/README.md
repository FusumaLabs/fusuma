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

Areas: `core`, `desktop` (Windows, macOS, Linux), `web`, `android`, `ios`, `linux-phone` (native postmarketOS, Phosh, Plasma Mobile, Sxmo and PureOS), `ubuntu-touch` (confined Lomiri Click showcase), `esp`, `embedded`, and `contributing`. Name every area you need: selecting a target does **not** implicitly select `core`. A missing required check or an explicitly selected unsupported host returns exit code 1; an unknown area returns 2. Optional checks produce warnings. Ordinary checks and `fix` without `--yes` do not install anything; `fix --yes` is a separate, explicitly mutating command.

Android SDK directory checks do not inspect SDK contents, a working NDK, signing tools or emulator availability. iOS checks do not inspect the installed Xcode SDK, simulator runtime, certificates or provisioning profile. Linux phone checks do not verify compositor, on-screen keyboard, session, cross-linker, graphics or device. Ubuntu Touch checks do not establish Docker daemon access, Focal SDK/cache, Click confinement or a working app. JSON `scope`, `build_verified`, `runtime_verified` and `device_verified` make that distinction explicit; a `ready` area is only a prerequisite-presence result. Run real builds and emulator/device acceptance independently.

The checks are data: `checks.toml`. Add your own areas with `--checks my.toml`. As a library, `examine(&checks, &probe, &[])`
takes a `Probe`, so the rules are tested against a made-up machine.

## Licence

MIT.

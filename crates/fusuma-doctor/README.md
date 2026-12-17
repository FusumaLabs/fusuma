# fusuma-doctor

`fusuma-doctor` checks whether this machine can build and run Fusuma apps for each target, and says what is missing.
It is a command-line tool and a library; it has no cargo features.

```toml
fusuma-doctor = "0.3"
```

Run the tool:

```text
cargo install fusuma-doctor --version 0.3
fusuma-doctor              # everything; only the Rust toolchain and the desktop fail the run
fusuma-doctor android ios  # these, and a missing piece fails the run
fusuma-doctor --list
```

Areas: `core`, `desktop` (Windows, macOS, Linux), `web`, `android`, `ios`, `linux-phone` (Ubuntu Touch, Plasma Mobile,
postmarketOS, Phosh, Librem), `esp` (ESP32-P4, -S3, -C6), `embedded` (Cortex-M and RISC-V, no_std), `contributing`.
Each missing piece comes with the command that installs it; a piece the target builds without is a warning.

The checks are data: `checks.toml`. Add your own areas with `--checks my.toml`. As a library, `examine(&checks, &probe, &[])`
takes a `Probe`, so the rules are tested against a made-up machine.

## Licence

MIT.

# fusuma-doctor

Does this machine build and run Fusuma apps? Like `flutter doctor`, for every target Fusuma has:

```text
cargo install fusuma-doctor
fusuma-doctor              # everything; only the Rust toolchain and the desktop fail the run
fusuma-doctor android ios  # these, and a missing piece fails the run
fusuma-doctor --list
```

Areas: `core`, `desktop` (Windows, macOS, Linux), `web`, `android`, `ios`, `linux-phone` (Ubuntu Touch, Plasma Mobile,
postmarketOS, Phosh, Librem), `esp` (ESP32-P4, -S3, -C6), `embedded` (Cortex-M and RISC-V, no_std), `contributing`.
Each missing piece comes with the command that installs it; a piece the target builds without is a warning.

The checks are data: `checks.toml`. Add your own areas with `--checks my.toml`. As a library, `examine(&checks, &probe, &[])`
takes a `Probe`, so the rules are tested against a made-up machine.

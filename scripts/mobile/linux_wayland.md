# Headless Linux showcase smoke (opt-in)

`linux_wayland.nu` runs the **actual prebuilt** Linux showcase on a private,
headless Sway compositor, not a simulator of a particular phone shell. The
caller provisions native Linux, Sway/wlroots with the headless and pixman
backends, `swaymsg`, `grim`, and Nushell. Optional `--key-probe` also needs
`wtype` and a compositor exposing the virtual-keyboard protocol. Do not run
Sway as root. There is no `sudo`, network access, package installation, or
Cargo invocation in this command.

```nu
nu scripts/linux-mobile.nu build
# Example target path on x86_64 GNU/Linux; use the host printed by build.
nu scripts/mobile/linux_wayland.nu run \
  --binary target/x86_64-unknown-linux-gnu/release/fusuma-showcase-mobile \
  --output target/wayland-mobile-smoke --key-probe
```

`--output` must be a new directory. A temporary private `XDG_RUNTIME_DIR`
is created; the harness requests 390×844 then 844×390, fullscreen, and
independently queries Sway for each actual output and surface size. It checks
exactly one Wayland `app_id`, its PID against `/proc/<pid>/exe`, and a PNG
header plus capture dimensions. It saves logs, portrait/landscape captures,
and `result.json`. Failure to start, find the expected process/window, change
geometry, focus, inject the optional key, or capture is a failure, not a skip.
The optional key uses `wtype -k Down` after Sway reports the window focused;
this confirms only that the injection command succeeded, **not** that the
showcase handled it. Sway and client are stopped on normal success or caught
failure. The output folder remains for diagnosis and is never overwritten.

This is not a screenshot comparison, a visual inspection, touch/scroll/focus
behavior test inside Fusuma, a keyboard-IME test, a native OSK/inset test,
accessibility coverage, display evidence, or phone-device acceptance. A
nonempty capture and a window rectangle cannot prove that the UI is usable.
Results are specifically scoped to Sway. `result.json` leaves the corresponding
acceptance fields false; it is not an attestation of shell or hardware support.
The harness must first pass on an authorized CI Linux host: local source tests
use synthetic IPC records, not an actual compositor.

## Shell-specific extension contract

Phosh, Plasma Mobile, and Sxmo need distinct sessions or purpose-built VM
images, with recorded image/version/architecture, compositor and shell
identity, target dimensions, installed real showcase package, and actual
runtime events. Each lane must independently observe launch, touch/scroll,
focus and text input with the shell's real on-screen keyboard, rotation and
insets, lifecycle and accessibility; reject missing/zero tests. Keep each
session isolated and fail closed if the actual compositor or injection
mechanism is unavailable. Generic headless Sway, merely setting desktop
environment variables, and capture-file existence cannot stand in for these
runs. Lomiri remains a separate confined Click package and runtime lane.

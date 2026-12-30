# Headless Android native integration candidate

This standalone **test-only** Android application runs a Gradle Managed Device
and implements an IME in the instrumentation target process. The showcase APK
is the separate prebuilt `fusuma-editor.apk`; neither its manifest nor production
code is modified. The test copies that exact APK into the harness as an asset,
checks its SHA-256 on the device, installs it, launches its native Activity and
selects the test IME. It requires a real Fusuma `InputConnection`, reads the
editor snapshot through that connection, and checks compose → delete → commit
and document persistence after actual landscape rotation. Return values alone
are not treated as editor acknowledgement: observed document text must change.

## Run (trusted disposable Linux runner only)

Provision x86_64 KVM (`/dev/kvm` accessible), JDK 17, Gradle compatible with AGP
8.9.2, Android SDK platform 35, build tools, emulator and API 35 x86_64
`aosp-atd` image. Prepopulate the Gradle/plugin and Maven caches with the pinned
dependencies; the command runs Gradle `--offline`. Verify a clean ephemeral
runner and sufficient disk. Do not route untrusted PR code to a trusted runner.

From the repository root, build the opt-in APK in the same checkout using
`nu scripts/android.nu build --editor-bridge`; then run:

```nu
nu scripts/ci/android_managed_device.nu \
  --sha (git rev-parse HEAD | str trim) \
  --apk target/android/fusuma-editor.apk \
  --taps 'X1:Y1,X2:Y2'
```

**The tap plan is a required input, not a supplied/faked success.** The current
native Android host has no accessibility adapter or stable semantic selectors;
a human must establish the coordinates to navigate to and focus the real Text
field on the pinned Pixel 6/API 35 profile. A missing/wrong plan fails when no
Fusuma editor connection arrives. Never discover it by randomly tapping or claim
a successful device run until a real execution records a passing result. Once
Android semantics exist, replace coordinates with identified accessible nodes.

The script requires a fresh harness build dir, exact Git SHA, a single fresh
JUnit XML with the exact non-skipped test and unchanged APK bytes. The named test
also checks the runtime-reported Android API level is 35 before installing the
APK; the Gradle device declaration alone is not that runtime check. The offline
source contract does not establish that the check ran or authenticate the device.
It does not
provision or install host dependencies, run on the developer's phone, or flash
anything. Managed-device system-image availability and runner KVM access must be
verified on the actual CI runner; tests and APK builds alone do not prove this
lane works. This checks software IME behavior and rotation, **not** TalkBack,
real hardware keys, physical-device behavior, or a full gallery layout audit.

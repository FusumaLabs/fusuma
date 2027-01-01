# Ubuntu Touch / Lomiri showcase: packaging gate

A dedicated [Qt/Fusuma showcase candidate](showcase/README.md) now packages the actual gallery using a private Rust/Qt CPU backing bridge. It has not yet been built, reviewed, installed or run on a device; its IME and accessibility support is incomplete. The ordinary Linux winit host remains independently unverified inside a confined Click application. A socket's existence alone cannot establish that connection or input behavior.

`nu scripts/ubuntu_touch.nu` is a read-only diagnostic: it checks for a Linux
session, an absolute existing `XDG_RUNTIME_DIR` and a Unix socket named by
`WAYLAND_DISPLAY`. It **always exits nonzero**: even an existing socket does not
establish protocol, AppArmor or input compatibility. Run it in the actual app
confinement when available. It does not create, install or launch a Click.

## Packaging constraints and provisional identity

The [UBports Click documentation](https://docs.ubports.com/en/latest/appdev/platform/click.html)
requires a `manifest.json` declaring package metadata and hooks, an AppArmor
profile JSON, and a `.desktop` launch entry. The
[UBports Focal porting guide](https://docs.ubports.com/en/latest/appdev/guides/port-to-focal.html)
uses framework `ubuntu-sdk-20.04`, AppArmor `policy_version: 20.04`, and
`X-Lomiri-Touch=true`. These settings describe **Focal**, not automatically
other Ubuntu Touch releases. The [Clickable configuration](https://clickable-ut.dev/en/latest/project-config.html)
provides explicit framework and target architecture; its
[Rust builder](https://clickable-ut.dev/en/latest/builders.html#rust) can build
Rust projects. This project has not run Clickable or established the SDK's
Rust/compiler/dependency compatibility. The
[UBports native app guidance](https://docs.ubports.com/en/latest/appdev/nativeapp/index.html)
recommends Qt and does not establish a winit Wayland connection in the Click
sandbox.

The shared Linux executable is `fusuma-showcase-mobile`, with desktop application
ID `org.fusuma.Showcase`. A possible distinct showcase Click package name is
`showcase.fusumalabs`, hook `showcase`. Store ownership and actual compatibility
are not established. The review script requires the showcase hook to contain
only its reviewed `apparmor` and `desktop` entries, and the AppArmor policy to
contain only empty `policy_groups` and `policy_version: 20.04`. Synthetic
Click archive controls cover extra hook and policy fields; they do not prove
that the sandbox or reviewer is effective, authenticate the archive, or validate
the target device. The bounded probe below uses its own `probe.fusumalabs`
identity and is not a showcase package.

## Confined shell probe (not Fusuma)

`probe/` is a minimal, pure-QML Clickable project using Focal's official Qt
entry point and an empty AppArmor policy-group list. It deliberately does not
bundle Fusuma, request elevated confinement, access the network, or record
entered text. Its touch counter, window dimensions, focus/keyboard field and
activation count let an operator observe baseline Qt shell behavior. They do
**not** test winit, a native Wayland socket, Fusuma rendering or accessibility.
Visible display is an observation, not an automatic pass. The local package ID
and maintainer are provisional and must not be published without ownership
review; `0.1.0` is the probe version, unrelated to the library release.

On an authorized Ubuntu Touch Focal device and a separately provisioned host
with Clickable, its supported SDK/container and a connected device, from `probe/`:

```text
clickable build
clickable install
clickable launch
```

These are operator actions, **not run by this repository's tests**. Review the
build and Click review output and verify the installed package and active
AppArmor confinement before interpreting the result; do not disable review or
confinement. Open the probe, tap the counter, rotate, enter composed text with
the system keyboard, background and resume. Record the OS image and device and
what actually worked or failed. The Qt window size is the app's logical size,
not a physical-pixel or safe-area measurement. Do not type confidential data.
No device, build or launch has yet been exercised for this project.

## Closure before treating the candidate as supported

1. Agree on the shared Linux showcase executable, app ID, owner/maintainer,
   icon and package/version identity; verify the exact Click naming and store
   ownership against the current target platform.
2. Select a supported Ubuntu Touch image and SDK framework, and verify
   framework/runtime ABI, build dependencies and AppArmor policy with the
   official review tools. No broad policy or sandbox bypass as a workaround.
3. Verify that the Qt candidate opens its confined native window and obtains the required software-keyboard/IME behavior. Separately, establish a real confined app-session Wayland connection and protocols before claiming that the existing winit host works on Lomiri.
4. Build and review the candidate manifest, policy, desktop entry, icon and locked offline recipe against the actual target SDK. Complete marked-text input, accessibility and system-inset integration, then exercise install, launch, background/resume, rotation, touch, keyboard/IME and accessibility on actual supported devices. Keep OS image, hardware and output evidence.

No SDK, font, asset, simulator or device was installed or accessed for this
note. A positive diagnostic or source fixture is **not** device acceptance.

# Ubuntu Touch / Lomiri showcase: packaging gate

The shared showcase's native Ubuntu Touch package is **not ready to launch**.
The ordinary Linux Wayland host must first be verified under the actual confined
Click application, not only in an SSH or desktop session. In particular we do
not yet know that the winit client can connect to Lomiri, draw a frame, or use
the shell's input method inside its application sandbox. A socket's existence
alone cannot answer any of those questions.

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

The Linux showcase is expected to use desktop application ID
`org.fusuma.Showcase`. A possible distinct Click package name is
`showcase.fusumalabs`, hook `showcase`. These are **proposals**, not verified
OpenStore ownership, and are not baked into a manifest. The common showcase
binary path/name is also not yet established. Do not construct or publish a
package using these placeholders.

## Closure before enabling a package or launch command

1. Agree on the shared Linux showcase executable, app ID, owner/maintainer,
   icon and package/version identity; verify the exact Click naming and store
   ownership against the current target platform.
2. Select a supported Ubuntu Touch image and SDK framework, and verify
   framework/runtime ABI, build dependencies and AppArmor policy with the
   official review tools. No broad policy or sandbox bypass as a workaround.
3. Obtain a real confined app-session Wayland connection and show required
   protocols and software-keyboard/IME behavior. If Lomiri's compositor or
   confinement does not support winit, implement an appropriate native host
   rather than advertising a working generic Wayland path.
4. Only then add the checked manifest, policy, desktop entry, icon, reproducible
   offline build/packaging recipe and launch instructions. Exercise install,
   launch, background/resume, rotation, touch, keyboard/IME and accessibility
   on actual supported devices. Keep OS image, hardware and output evidence.

No SDK, font, asset, simulator or device was installed or accessed for this
note. A positive diagnostic or source fixture is **not** device acceptance.

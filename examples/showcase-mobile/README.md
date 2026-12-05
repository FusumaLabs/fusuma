# showcase-mobile

The Fusuma gallery on a phone: the same `fusuma-gallery` app as the desktop window, the web page and the ESP32 firmware, hosted by
`fusuma-platform-desktop` (winit runs on Android and iOS).

```sh
nu scripts/android.nu run     # build for arm64 and x86_64, pack and sign the APK, install and start it
nu scripts/android.nu shot    # /tmp/fusuma-android.png
nu scripts/android.nu log     # the app's log

nu scripts/ios.nu run         # build the simulator app, install and start it
```

Needs the Android SDK with an NDK, `cargo-ndk` and the targets `aarch64-linux-android`, `x86_64-linux-android` (and
`aarch64-apple-ios-sim` for iOS, with an iOS simulator runtime). The renderer is chosen from the hardware as on the desktop: Vello GPU
where there is a GPU, Vello CPU otherwise.

#!/usr/bin/env nu
# Hosted, opt-in mobile compilation. This never installs to a device or publishes.
use ../linux-mobile.nu [native-linux-target]

export def trusted-ref [ref: string, actual: string, expected: string] {
    if $ref not-in ['refs/heads/main' 'refs/heads/mobile-native-integration'] {
        error make {msg: 'mobile qualification accepts only main or the owner integration branch'}
    }
    if not ($actual =~ '^[0-9a-f]{40}$') or $expected != $actual {
        error make {msg: 'expected SHA must exactly match the checked-out full commit'}
    }
}

export def required-file [path: string] {
    if not ($path | path exists) or ($path | path type) != 'file' or ((ls -l $path | get 0.size) == 0b) {
        error make {msg: $'missing or empty artifact: ($path)'}
    }
}

def checked [program: string, ...args: string] {
    let result = (do { run-external $program ...$args } | complete)
    if $result.exit_code != 0 { error make {msg: $'($program) failed: ($result.stderr)'} }
    if ($result.stdout | is-not-empty) { print $result.stdout }
}

def 'main guard' [ref: string, actual: string, expected: string] {
    trusted-ref $ref $actual $expected
    let checkout = (do { ^git rev-parse HEAD } | complete)
    if $checkout.exit_code != 0 or ($checkout.stdout | str trim) != $actual {
        error make {msg: 'checkout does not match requested SHA'}
    }
}

# The hosted runner must have Android SDK cmdline-tools, Java, zip and unzip.
# Only this explicit CI lane installs these packages, never a developer invocation.
def 'main android' [] {
    let sdk = ($env.ANDROID_HOME? | default '')
    if ($sdk | is-empty) { error make {msg: 'ANDROID_HOME is required'} }
    let sdkmanager = ($sdk | path join cmdline-tools latest bin sdkmanager)
    required-file $sdkmanager
    checked $sdkmanager '--install' 'platforms;android-35' 'build-tools;35.0.0' 'ndk;27.2.12479018'
    checked rustup target add aarch64-linux-android x86_64-linux-android
    checked cargo install cargo-ndk '--version' '4.1.2' '--locked'
    checked cargo fetch '--locked'
    let key = ($nu.home-dir | path join .android debug.keystore)
    if ($key | path exists) { error make {msg: 'expected a fresh hosted debug keystore'} }
    mkdir ($nu.home-dir | path join .android)
    checked keytool '-genkeypair' '-keystore' $key '-storepass' android '-alias' androiddebugkey '-keypass' android '-dname' 'CN=Android Debug,O=Android,C=US' '-keyalg' RSA '-keysize' 2048 '-validity' 3650
    let ndk = ($sdk | path join ndk 27.2.12479018)
    with-env {ANDROID_NDK_HOME: $ndk, ANDROID_NDK_ROOT: $ndk} {
        checked nu '--no-config-file' scripts/android.nu build
        # Separate, explicitly experimental APK with actual Java and Rust JNI bytes.
        checked nu '--no-config-file' scripts/android.nu build '--editor-bridge'
    }
    required-file target/android/fusuma.apk
    required-file target/android/fusuma-editor.apk
}

def 'main linux-arm64' [] {
    let arch = (do { ^uname -m } | complete)
    if $nu.os-info.name != 'linux' or $arch.exit_code != 0 or ($arch.stdout | str trim) != 'aarch64' { error make {msg: 'native Linux arm64 runner required'} }
    # The binary uploaded below must be from this invocation, not an old file
    # or a different inherited Cargo target directory. Do not remove prior data.
    let target_dir = (pwd | path join target mobile-qualification-linux-arm64)
    if ($target_dir | path exists -n) { error make {msg: 'Linux ARM64 qualification target directory must be fresh'} }
    let compiler = ($env.RUSTC? | default 'rustc')
    let result = (do { ^$compiler -vV } | complete)
    if (native-linux-target $result) != 'aarch64-unknown-linux-gnu' {
        error make {msg: 'Linux ARM64 qualification needs the aarch64-unknown-linux-gnu compiler host'}
    }
    checked cargo fetch '--locked'
    with-env {CARGO_TARGET_DIR: $target_dir} {
        checked nu '--no-config-file' scripts/linux-mobile.nu build
    }
    required-file ($target_dir | path join aarch64-unknown-linux-gnu release fusuma-showcase-mobile)
}

def 'main ios' [] {
    if $nu.os-info.name != 'macos' { error make {msg: 'native macOS/Xcode runner required'} }
    checked rustup target add aarch64-apple-ios-sim aarch64-apple-ios
    checked cargo fetch '--locked'
    checked nu '--no-config-file' scripts/gallery-ios.nu build
    required-file target/ios-gallery/FusumaGallery.app/FusumaGallery
    # The device target is compile-only: signing needs an operator's own credentials.
    checked cargo build '--locked' '--offline' '--jobs' '2' '--release' '-p' fusuma-gallery-ios '--target' aarch64-apple-ios
    required-file target/aarch64-apple-ios/release/libfusuma_gallery_ios.a
    checked tar '-czf' target/ios-gallery-simulator.tar.gz '-C' target/ios-gallery FusumaGallery.app
    required-file target/ios-gallery-simulator.tar.gz
}

def main [] { error make {msg: 'select guard, android, ios or linux-arm64'} }

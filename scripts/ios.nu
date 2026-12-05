#!/usr/bin/env nu
# The showcase as an iOS app in the simulator: `nu scripts/ios.nu build` makes target/ios/Fusuma.app, `run` also installs
# it on a booted (or the first available) iPhone simulator and starts it, `shot` saves a screenshot, `log` its log.
# Needs Xcode, an iOS simulator runtime (`xcodebuild -downloadPlatform iOS`) and the Rust target aarch64-apple-ios-sim.
# A real device needs the target aarch64-apple-ios and a signing identity, which this script does not set up.

const BUNDLE = "dev.dodaitech.fusuma.showcase"
const TARGET = "aarch64-apple-ios-sim"
const APP = "target/ios/Fusuma.app"

# Makes the .app (the executable and its Info.plist), signed ad hoc as the simulator wants.
def "main build" [] {
    # iOS 26 and later refuse an app linked against their SDK unless it uses UIScene, which winit 0.30 does not yet: the binary
    # says it was built against SDK 18 (and runs on 15 and later) until winit does.
    with-env { CARGO_TARGET_AARCH64_APPLE_IOS_SIM_RUSTFLAGS: "-C link-arg=-Wl,-platform_version,ios-simulator,15.0,18.0" } {
        ^cargo build --release -p fusuma-showcase-mobile --target $TARGET
    }
    rm -rf $APP
    mkdir $APP
    cp $"target/($TARGET)/release/fusuma-showcase-mobile" $APP
    cp examples/showcase-mobile/ios/Info.plist $"($APP)/Info.plist"
    ^codesign --force --sign - $APP
    print $"built ($APP)"
}

# The simulator to use: the booted one, else the first iPhone, booted.
def device [] {
    let all = (^xcrun simctl list devices available --json | from json | get devices | transpose runtime list | get list | flatten)
    let booted = ($all | where state == Booted)
    if ($booted | is-not-empty) { return ($booted | first | get udid) }
    let phone = ($all | where { |d| $d.name | str starts-with "iPhone" } | first)
    ^xcrun simctl boot $phone.udid
    try { ^open -a Simulator }
    $phone.udid
}

# Builds, installs and starts the app.
def "main run" [] {
    main build
    let udid = (device)
    ^xcrun simctl install $udid $APP
    ^xcrun simctl launch $udid $BUNDLE
}

# Saves what the simulator shows to /tmp/fusuma-ios.png.
def "main shot" [] {
    ^xcrun simctl io (device) screenshot /tmp/fusuma-ios.png
}

# The app's log lines of the last minute.
def "main log" [] {
    ^xcrun simctl spawn (device) log show --last 1m --predicate 'process == "fusuma-showcase-mobile"' --style compact
}

def main [] { help main }

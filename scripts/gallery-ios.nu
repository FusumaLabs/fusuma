#!/usr/bin/env nu
# Build and run the CPU gallery on a booted Apple Silicon iOS simulator.
# nu scripts/gallery-ios.nu build | run | shot [path]

const PACKAGE = "org.fusuma.gallery.ios"

def target-dir [] { $env.CARGO_TARGET_DIR? | default "target" | path expand }
def app-dir [] { target-dir | path join ios-gallery FusumaGallery.app }

def checked [result: record, label: string] {
    if $result.exit_code != 0 { error make {msg: $"($label) failed: ($result.stderr)"} }
    if ($result.stdout | is-not-empty) { print $result.stdout }
}

def "main build" [] {
    let target = (target-dir)
    let app = (app-dir)
    mkdir $app
    checked (^cargo build --locked --release -p fusuma-gallery-ios --target aarch64-apple-ios-sim | complete) "cargo build"
    let sdk = (^xcrun --sdk iphonesimulator --show-sdk-path | str trim)
    let library = ($target | path join aarch64-apple-ios-sim release libfusuma_gallery_ios.a)
    checked (^xcrun --sdk iphonesimulator clang -arch arm64 -isysroot $sdk -mios-simulator-version-min=15.0 -fobjc-arc -framework UIKit -framework QuartzCore -framework CoreGraphics -framework Foundation examples/gallery-ios/ios/main.m $library -o ($app | path join FusumaGallery) | complete) "clang"
    cp examples/gallery-ios/ios/Info.plist ($app | path join Info.plist)
    checked (^codesign --force --sign - $app | complete) "codesign"
    print $"built ($app)"
}

def "main run" [] {
    main build
    checked (^xcrun simctl install booted (app-dir) | complete) "simctl install"
    checked (^xcrun simctl launch booted $PACKAGE | complete) "simctl launch"
}

def "main shot" [path: string = "/tmp/sumie/fusuma-ios.png"] {
    checked (^xcrun simctl io booted screenshot $path | complete) "simctl screenshot"
    print $"saved ($path)"
}

def main [] { help main }

#!/usr/bin/env nu
# Build and run the CPU gallery on a booted Apple Silicon iOS simulator.
# `build-device` separately builds for a physical device using explicitly supplied signing inputs.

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

# Validate only the decoded signing claims and operator input; this does not authenticate a profile.
export def device-signing-plan [identity: string, bundle: string, team: string, app_id: string, get_task_allow: bool] {
    if ($identity | str trim | is-empty) or $identity == '-' { error make {msg: 'provide a real signing identity, not ad-hoc signing'} }
    if not ($bundle =~ '^[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)+$') { error make {msg: 'bundle identifier must be a reverse-DNS identifier without wildcards'} }
    if not ($team =~ '^[A-Z0-9]{10}$') { error make {msg: 'profile must contain a ten-character team identifier'} }
    if $app_id != $'($team).($bundle)' { error make {msg: 'profile must explicitly permit this team and bundle identifier; wildcard profiles are not accepted'} }
    {identity: $identity, bundle: $bundle, team: $team, app_id: $app_id, get_task_allow: $get_task_allow}
}

# The extracted Platform property must be an array, not a string containing iOS.
# Like the other decoded claims, this does not authenticate the profile.
export def device-profile-platform [result: record] {
    if $result.exit_code != 0 { error make {msg: 'profile platforms extraction failed'} }
    let platforms = (try { $result.stdout | from json } catch { error make {msg: 'invalid profile platforms JSON'} })
    if not (($platforms | describe) | str starts-with 'list') { error make {msg: 'profile platforms must be an array of strings'} }
    if not ($platforms | all {|platform| ($platform | describe) == 'string' }) { error make {msg: 'profile platforms must be an array of strings'} }
    if 'iOS' not-in $platforms { error make {msg: 'provisioning profile does not declare iOS'} }
}

# Inspect the actual linked image with Apple tools. Reject multiple/legacy build
# commands rather than guessing which platform applies. This is not a signature check.
export def device-macho-platform [arch: record, build: record] {
    if $arch.exit_code != 0 or ($arch.stdout | str trim) != 'arm64' {
        error make {msg: 'device image must have exactly the arm64 architecture'}
    }
    if $build.exit_code != 0 { error make {msg: 'device image build-version inspection failed'} }
    let lines = ($build.stdout | lines | each {|line| $line | str trim })
    let commands = ($lines | where {|line| $line =~ '^cmd\s+' })
    let platforms = ($lines | where {|line| $line =~ '^platform\s+' })
    if $commands != ['cmd LC_BUILD_VERSION'] or $platforms != ['platform IOS'] {
        error make {msg: 'device image must have one iOS LC_BUILD_VERSION command'}
    }
}

# A missing debug entitlement means false; a failed extract, invalid JSON or wrong type is not absence.
# This only inspects decoded claims and cannot authenticate the profile or its signing authority.
export def device-profile-debug [result: record] {
    if $result.exit_code != 0 { error make {msg: 'profile entitlements extraction failed'} }
    let entitlements = (try { $result.stdout | from json } catch { error make {msg: 'invalid profile entitlements JSON'} })
    if not (($entitlements | describe) | str starts-with 'record') { error make {msg: 'profile entitlements must be a dictionary'} }
    if 'get-task-allow' not-in ($entitlements | columns) { return false }
    let debug = ($entitlements | get 'get-task-allow')
    if ($debug | describe) != 'bool' { error make {msg: 'get-task-allow must be a boolean'} }
    $debug
}

# Make only the entitlements required to run this gallery, not every permission in the profile.
export def device-entitlements [plan: record] {
    let debug = if $plan.get_task_allow { '<true/>' } else { '<false/>' }
    $'<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>application-identifier</key><string>($plan.app_id)</string>
<key>com.apple.developer.team-identifier</key><string>($plan.team)</string>
<key>get-task-allow</key>($debug)
</dict></plist>
'
}

def output-of [result: record, label: string] {
    if $result.exit_code != 0 { error make {msg: $"($label) failed: ($result.stderr)"} }
    $result.stdout | str trim
}

# Produce a signed physical-device .app; explicitly supplied profile and identity are never provisioned or installed here.
def "main build-device" [--identity: string, --profile: path, --bundle-id: string, --output: path] {
    if ($identity | is-empty) or ($profile | is-empty) or ($bundle_id | is-empty) or ($output | is-empty) {
        error make {msg: 'build-device requires --identity, --profile, --bundle-id and --output'}
    }
    let profile = ($profile | path expand)
    let app = ($output | path expand)
    if not ($profile | path exists) or (($profile | path type) != 'file') { error make {msg: 'profile must be an existing regular file'} }
    if ($app | path exists) or not ($app | str ends-with '.app') { error make {msg: 'output must be a new .app path'} }
    # Decode in a fresh temporary directory. Xcode and the device make the authoritative signing decision.
    let tmp = (output-of (do { ^mktemp -d -t fusuma-ios-profile } | complete) 'mktemp')
    try {
        let decoded = ($tmp | path join profile.plist)
        let raw = (do { ^security cms -D -i $profile } | complete)
        if $raw.exit_code != 0 { error make {msg: $'profile decode failed: ($raw.stderr)'} }
        $raw.stdout | save --raw $decoded
        let platforms = (do { ^plutil -extract Platform json -o - $decoded } | complete)
        device-profile-platform $platforms
        let team = (output-of (do { ^plutil -extract TeamIdentifier.0 raw -o - $decoded } | complete) 'profile team')
        let app_id = (output-of (do { ^plutil -extract Entitlements.application-identifier raw -o - $decoded } | complete) 'profile application identifier')
        let expiration = (output-of (do { ^plutil -extract ExpirationDate raw -o - $decoded } | complete) 'profile expiration')
        if (($expiration | into datetime) <= (date now)) { error make {msg: 'provisioning profile is expired'} }
        let entitlement_result = (do { ^plutil -extract Entitlements json -o - $decoded } | complete)
        let debug = (device-profile-debug $entitlement_result)
        let plan = (device-signing-plan $identity $bundle_id $team $app_id $debug)
        let entitlements = ($tmp | path join entitlements.plist)
        device-entitlements $plan | save --raw $entitlements
        let target = (target-dir)
        checked (^cargo build --locked --offline --jobs 2 --release -p fusuma-gallery-ios --target aarch64-apple-ios | complete) 'cargo build'
        let sdk = (output-of (do { ^xcrun --sdk iphoneos --show-sdk-path } | complete) 'iOS SDK')
        mkdir $app
        let library = ($target | path join aarch64-apple-ios release libfusuma_gallery_ios.a)
        checked (^xcrun --sdk iphoneos clang -arch arm64 -isysroot $sdk -miphoneos-version-min=15.0 -fobjc-arc -framework UIKit -framework QuartzCore -framework CoreGraphics -framework Foundation examples/gallery-ios/ios/main.m $library -o ($app | path join FusumaGallery) | complete) 'clang'
        let executable = ($app | path join FusumaGallery)
        device-macho-platform (do { ^xcrun lipo -archs $executable } | complete) (do { ^xcrun vtool -show-build $executable } | complete)
        cp examples/gallery-ios/ios/Info.plist ($app | path join Info.plist)
        checked (^plutil -replace CFBundleIdentifier -string $bundle_id ($app | path join Info.plist) | complete) 'bundle identifier'
        cp $profile ($app | path join embedded.mobileprovision)
        checked (^codesign --sign $identity --entitlements $entitlements $app | complete) 'codesign'
        checked (^codesign --verify --strict --verbose=2 $app | complete) 'codesign verify'
        print $'built ($app); install only on a device authorized by the profile'
    } catch {|err|
        rm -r $tmp
        error make $err
    }
    rm -r $tmp
}

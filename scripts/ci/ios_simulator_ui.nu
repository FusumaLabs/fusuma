#!/usr/bin/env nu
# Explicit opt-in; creates, boots and deletes ONE new simulator, never an existing device.
# Build prerequisites: Apple Silicon macOS, installed iOS simulator runtime/device type,
# aarch64-apple-ios-sim Rust target, and a pre-fetched locked Cargo cache.

const PROJECT = 'examples/gallery-ios/tests/ios-ui/FusumaUITests.xcodeproj'
const TEST = '-[GalleryUITests.GalleryUITests testKeyboardFocusEditingAndRotation]'

# Positive witness: one named XCTest completed, successful suite, no skips/failures.
export def passed [log: string]: nothing -> bool {
    let lines = ($log | lines | each {|line| $line | str trim })
    let cases = ($lines | where {|line| $line | str starts-with 'Test Case ' })
    let expected = $"Test Case '($TEST)' passed"
    let started = $"Test Case '($TEST)' started."
    let success = ($cases | where {|line| $line | str starts-with $expected })
    let start = ($cases | where {|line| $line == $started })
    (($start | length) == 1) and (($success | length) == 1) and (($cases | length) == 2) and ('** TEST SUCCEEDED **' in $lines) and not ('** TEST FAILED **' in $lines)
}

def checked [program: string, ...args: string]: nothing -> string {
    let result = (do { run-external $program ...$args } | complete)
    if $result.exit_code != 0 { error make {msg: $'($program) failed: ($result.stderr)\n($result.stdout)'} }
    $result.stdout
}

def main [--device-type: string, --runtime: string, --output: path] {
    if $nu.os-info.name != 'macos' { error make {msg: 'Apple macOS and Xcode are required'} }
    if ($device_type | is-empty) or ($runtime | is-empty) or ($output | is-empty) {
        error make {msg: 'require --device-type, --runtime, and a fresh --output directory'}
    }
    let out = ($output | path expand)
    if ($out | path exists) { error make {msg: 'output must not already exist'} }
    mkdir $out
    let target = ($env.CARGO_TARGET_DIR? | default 'target' | path expand)
    let library = ($target | path join aarch64-apple-ios-sim release libfusuma_gallery_ios.a)
    checked cargo build '--locked' '--offline' '--jobs' '2' '--release' '-p' fusuma-gallery-ios '--target' aarch64-apple-ios-sim | ignore
    if not ($library | path exists) { error make {msg: 'missing simulator static library'} }
    let name = $'Fusuma-CI-($nu.pid)'
    let id = (checked xcrun simctl create $name $device_type $runtime | str trim)
    if not ($id =~ '^[0-9A-Fa-f]{8}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{12}$') {
        error make {msg: 'simctl create did not return a valid UUID; no deletion attempted'}
    }
    let result = (try {
        checked xcrun simctl boot $id | ignore
        checked xcrun simctl bootstatus $id '-b' | ignore
        let run = (do {
            ^xcodebuild test -project $PROJECT -scheme FusumaUITests -destination $'platform=iOS Simulator,id=($id)' -parallel-testing-enabled NO -maximum-concurrent-test-simulator-destinations 1 -derivedDataPath ($out | path join DerivedData) -resultBundlePath ($out | path join Results.xcresult) $'FUSUMA_IOS_LIB=($library)' CODE_SIGNING_ALLOWED=NO
        } | complete)
        $run.stdout | save --force ($out | path join xcodebuild.stdout.log)
        $run.stderr | save --force ($out | path join xcodebuild.stderr.log)
        if $run.exit_code != 0 or not (passed $run.stdout) or not (($out | path join Results.xcresult) | path exists) {
            error make {msg: 'XCUITest did not produce the unique named passing result; inspect output directory'}
        }
        {ok: true}
    } catch {|err| {ok: false, error: $err.msg} })
    # Delete exactly the UUID returned by this invocation's successful create call.
    let deletion = (do { ^xcrun simctl delete $id } | complete)
    if $deletion.exit_code != 0 { error make {msg: $'could not delete owned simulator ($id): ($deletion.stderr)'} }
    if not $result.ok { error make {msg: $result.error} }
    print $'PASS: named XCUITest; logs and result bundle in ($out)'
}

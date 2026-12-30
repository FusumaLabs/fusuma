#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../gallery-ios.nu [device-signing-plan device-entitlements device-profile-debug device-profile-platform device-macho-platform]

const TEAM = 'A1B2C3D4E5'
const BUNDLE = 'org.example.fusumagallery'
const APP_ID = 'A1B2C3D4E5.org.example.fusumagallery'
const SCRIPT = (path self | path dirname | path join '..' 'gallery-ios.nu')

def 'test iOS device: explicit identity profile and bundle are bound' [] {
    let p = (device-signing-plan 'Apple Development: Example' $BUNDLE $TEAM $APP_ID true)
    let e = (device-entitlements $p)
    assert ($e | str contains $'<key>application-identifier</key><string>($APP_ID)</string>')
    assert ($e | str contains '<key>get-task-allow</key><true/>')
    let release = (device-entitlements (device-signing-plan 'Apple Distribution: Example' $BUNDLE $TEAM $APP_ID false))
    assert ($release | str contains '<key>get-task-allow</key><false/>')
    assert (not ($release | str contains 'aps-environment'))
}

def 'test iOS device: invalid or mismatched signing claims are refused' [] {
    assert error {|| device-signing-plan '-' $BUNDLE $TEAM $APP_ID false }
    assert error {|| device-signing-plan '  ' $BUNDLE $TEAM $APP_ID false }
    assert error {|| device-signing-plan 'identity' 'org.example.*' $TEAM $APP_ID false }
    assert error {|| device-signing-plan 'identity' 'org.example.bad</string>' $TEAM $APP_ID false }
    assert error {|| device-signing-plan 'identity' $BUNDLE 'bad-team' $APP_ID false }
    assert error {|| device-signing-plan 'identity' $BUNDLE $TEAM 'A1B2C3D4E5.*' false }
    assert error {|| device-signing-plan 'identity' $BUNDLE $TEAM 'ZZZZZZZZZZ.org.example.fusumagallery' false }
}

def 'test iOS device: profile platform requires an exact array element' [] {
    device-profile-platform {exit_code: 0 stdout: '["iOS"]' stderr: ''}
    device-profile-platform {exit_code: 0 stdout: '["macOS", "iOS"]' stderr: ''}
    let scalar_error = (try { device-profile-platform {exit_code: 0 stdout: '"not-iOS"' stderr: ''}; 'accepted' } catch {|err| $err.msg })
    assert equal $scalar_error 'profile platforms must be an array of strings'
    for stdout in ['"not-iOS"' '"iOS"' '[]' '["not-iOS"]' '["iOS", null]' '["iOS", 1]' '{}' 'null' 'invalid'] {
        assert error {|| device-profile-platform {exit_code: 0 stdout: $stdout stderr: ''} }
    }
    assert error {|| device-profile-platform {exit_code: 1 stdout: '["iOS"]' stderr: 'extract failed'} }
    let source = (open --raw $SCRIPT)
    assert ($source | str contains 'device-profile-platform $platforms')
}

def 'test iOS device: linked image must report one arm64 iOS build version' [] {
    let arm = {exit_code: 0 stdout: "arm64\n" stderr: ''}
    let ios = {exit_code: 0 stdout: "image:\nLoad command 1\n cmd LC_BUILD_VERSION\n platform IOS\n minos 15.0\n" stderr: ''}
    device-macho-platform $arm $ios
    for stdout in ['arm64 x86_64' 'arm64e' '' 'x86_64'] {
        assert error {|| device-macho-platform ($arm | upsert stdout $stdout) $ios }
    }
    assert error {|| device-macho-platform ($arm | upsert exit_code 1) $ios }
    assert error {|| device-macho-platform $arm ($ios | upsert exit_code 1) }
    for stdout in [
        "cmd LC_BUILD_VERSION\n platform IOSSIMULATOR"
        "cmd LC_BUILD_VERSION\n platform MACOS"
        'cmd LC_VERSION_MIN_IPHONEOS'
        "cmd LC_BUILD_VERSION\n platform IOS\n cmd LC_BUILD_VERSION\n platform IOSSIMULATOR"
        "cmd LC_BUILD_VERSION\n platform IOS\n platform IOS"
        'platform IOS'
        ''
    ] {
        assert error {|| device-macho-platform $arm ($ios | upsert stdout $stdout) }
    }
    let source = (open --raw $SCRIPT)
    assert ($source | str contains 'device-macho-platform (do { ^xcrun lipo -archs $executable }')
    assert ($source | str contains '^xcrun vtool -show-build $executable')
}

def 'test iOS device: profile entitlement extraction fails closed' [] {
    assert equal (device-profile-debug {exit_code: 0 stdout: '{"get-task-allow":true}' stderr: ''}) true
    assert equal (device-profile-debug {exit_code: 0 stdout: '{"get-task-allow":false}' stderr: ''}) false
    assert equal (device-profile-debug {exit_code: 0 stdout: '{}' stderr: ''}) false
    for stdout in ['{"get-task-allow":"false"}' '{"get-task-allow":null}' '{"get-task-allow":0}' '[]' 'invalid'] {
        assert error {|| device-profile-debug {exit_code: 0 stdout: $stdout stderr: ''} }
    }
    assert error {|| device-profile-debug {exit_code: 1 stdout: '{}' stderr: 'extract failed'} }
}

def 'test iOS device: missing explicit build inputs fail before tools run' [] {
    let result = (do { ^nu --no-config-file $SCRIPT build-device } | complete)
    assert ($result.exit_code != 0)
    assert ($result.stderr | str contains 'requires --identity')
}

def main [] { run-tests }

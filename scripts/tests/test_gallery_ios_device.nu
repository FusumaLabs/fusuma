#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../gallery-ios.nu [device-signing-plan device-entitlements]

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

def 'test iOS device: missing explicit build inputs fail before tools run' [] {
    let result = (do { ^nu --no-config-file $SCRIPT build-device } | complete)
    assert ($result.exit_code != 0)
    assert ($result.stderr | str contains 'requires --identity')
}

def main [] { run-tests }

#!/usr/bin/env nu
use std/assert
use runner.nu *

const SCRIPT = (path self | path dirname | path join '..' android.nu)

# Stop before cargo or any Android tool: synthetic roots intentionally have no NDK.
def 'test Android showcase: SDK root fallback agrees with Doctor' [] {
    let root = (^mktemp -d | str trim)
    let home = ($root | path join home)
    let sdk = ($root | path join sdk)
    let preferred = ($root | path join preferred)
    mkdir $home $sdk ($preferred | path join ndk)
    for primary in ['' ($root | path join missing)] {
        let result = (with-env {HOME: $home, ANDROID_HOME: $primary, ANDROID_SDK_ROOT: $sdk, ANDROID_NDK_HOME: ''} {
            do { ^nu --no-config-file $SCRIPT build } | complete
        })
        assert ($result.exit_code != 0)
        assert ($result.stderr | str contains 'Android SDK directory not found:')
    }
    let preferred_result = (with-env {HOME: $home, ANDROID_HOME: $preferred, ANDROID_SDK_ROOT: $sdk, ANDROID_NDK_HOME: ''} {
        do { ^nu --no-config-file $SCRIPT build } | complete
    })
    assert ($preferred_result.exit_code != 0)
    assert ($preferred_result.stderr | str contains 'No installed versions in')
    let no_root = (with-env {HOME: $home, ANDROID_HOME: '', ANDROID_SDK_ROOT: '', ANDROID_NDK_HOME: ''} {
        do { ^nu --no-config-file $SCRIPT build } | complete
    })
    assert ($no_root.exit_code != 0)
    assert ($no_root.stderr | str contains 'Android SDK not found')
    rm -r $root
}

def main [] { run-tests }

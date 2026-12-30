#!/usr/bin/env nu
# Opt-in Apple-tool control; no SDK, signing, installation, or Cargo is used.
use std/assert
use ../gallery-ios.nu [device-macho-platform]

def main [] {
    let made = (do { ^mktemp -d -t fusuma-macho-fixture } | complete)
    if $made.exit_code != 0 { error make {msg: 'cannot create fixture directory'} }
    let dir = ($made.stdout | str trim)
    try {
        let source = ($dir | path join fixture.c)
        'int example(void) { return 0; }' | save --raw $source
        for target in ['arm64-apple-ios15.0' 'arm64-apple-ios15.0-simulator' 'arm64-apple-macos14.0'] {
            let object = ($dir | path join $'($target).o')
            let compile = (do { ^xcrun clang -target $target -isysroot / -c $source -o $object } | complete)
            if $compile.exit_code != 0 { error make {msg: $'fixture compilation failed: ($compile.stderr)'} }
            let arch = (do { ^xcrun lipo -archs $object } | complete)
            let build = (do { ^xcrun vtool -show-build $object } | complete)
            assert equal $arch.exit_code 0
            assert equal ($arch.stdout | str trim) 'arm64'
            assert equal $build.exit_code 0
            let expected = if $target == 'arm64-apple-ios15.0' { 'platform IOS' } else if $target == 'arm64-apple-ios15.0-simulator' { 'platform IOSSIMULATOR' } else { 'platform MACOS' }
            assert (($build.stdout | lines | each {|line| $line | str trim }) | any {|line| $line == $expected })
            if $target == 'arm64-apple-ios15.0' {
                device-macho-platform $arch $build
            } else {
                assert error {|| device-macho-platform $arch $build }
            }
        }
        print 'Apple clang object fixtures: iOS accepted, simulator and macOS rejected'
    } catch {|err|
        rm -r $dir
        error make $err
    }
    rm -r $dir
}

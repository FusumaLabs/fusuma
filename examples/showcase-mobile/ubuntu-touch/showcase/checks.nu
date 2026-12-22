#!/usr/bin/env nu
use std/assert
const HERE = (path self | path dirname)

# Clickable substitutes the target architecture when building the Click; a fixed
# host architecture or an absent field is not evidence of an ARM package.
export def check-manifest [manifest: record] {
    assert equal ($manifest | get -o architecture) '@CLICK_ARCH@'
    assert equal ($manifest | get -o framework) ubuntu-sdk-20.04
}

def main [] {
    let manifest = (open ($HERE | path join manifest.json))
    let policy = (open ($HERE | path join apparmor.json))
    let config = (open ($HERE | path join clickable.yaml))
    let cargo = (open ($HERE | path join Cargo.toml))
    let cpp = (open --raw ($HERE | path join main.cpp))
    let rust = (open --raw ($HERE | path join src lib.rs))
    let cmake = (open --raw ($HERE | path join CMakeLists.txt))
    check-manifest $manifest
    assert equal $manifest.hooks.showcase.apparmor apparmor.json
    assert equal $policy.policy_groups []
    assert equal $policy.policy_version 20.04
    assert equal $config.builder cmake
    assert ($config.prebuild | str contains '--locked --offline')
    assert ($config.prebuild | str contains '--target ${ARCH_RUST}')
    assert ($cargo.dependencies | columns | any {|x| $x == 'fusuma-gallery' })
    assert ($cmake | str contains 'libfusuma_lomiri_showcase.a')
    assert ($cmake | str contains 'lib/${CMAKE_LIBRARY_ARCHITECTURE}/bin')
    assert ($rust | str contains 'Showcase::new')
    assert ($rust | str contains 'app.frame(renderer)')
    assert ($cpp | str contains 'QImage::Format_ARGB32_Premultiplied).copy()')
    for suffix in [new free display touch text backspace keyboard frame pixels] {
        let symbol = $'fusuma_lomiri_($suffix)'
        assert ($rust | str contains $symbol)
        assert ($cpp | str contains $symbol)
    }
    assert not ($cpp | str contains 'fusuma_ios_')
    print 'Ubuntu Touch Fusuma source/packaging checks passed; no app built or run'
}

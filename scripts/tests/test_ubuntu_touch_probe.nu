#!/usr/bin/env nu
use std/assert
use runner.nu *

const PROBE = (path self | path dirname | path join '..' '..' 'examples' 'showcase-mobile' 'ubuntu-touch' 'probe')

def 'test ubuntu touch probe: click hooks remain confined and complete' [] {
    let manifest = (open ($PROBE | path join manifest.json))
    let policy = (open ($PROBE | path join apparmor.json))
    let config = (open ($PROBE | path join clickable.yaml))
    assert equal $manifest.name 'probe.fusumalabs'
    assert equal $manifest.framework 'ubuntu-sdk-20.04'
    assert equal $manifest.architecture all
    assert equal ($manifest.hooks | columns) [probe]
    assert equal $manifest.hooks.probe.apparmor 'apparmor.json'
    assert equal $manifest.hooks.probe.desktop 'probe.desktop'
    assert equal $policy.policy_groups []
    assert equal $policy.policy_version 20.04
    assert equal $config.builder pure
    assert equal $config.framework $manifest.framework
    assert (not ('skip_review' in ($config | columns)))
    assert (not ('ignore_review_errors' in ($config | columns)))
    for file in [Main.qml probe.svg probe.desktop] { assert (($PROBE | path join $file) | path exists) }
}

def 'test ubuntu touch probe: launcher and visible distinction' [] {
    let desktop = (open --raw ($PROBE | path join probe.desktop))
    let qml = (open --raw ($PROBE | path join Main.qml))
    assert ($desktop | str contains 'Exec=qmlscene Main.qml')
    assert ($desktop | str contains 'X-Lomiri-Touch=true')
    assert (not ($desktop | str contains 'X-Ubuntu-XMir-Enable'))
    assert ($qml | str contains 'this is not Fusuma')
    assert ($qml | str contains 'TextField')
    assert ($qml | str contains 'onActiveChanged')
    assert ($qml | str contains 'onClicked')
}

def main [] { run-tests }

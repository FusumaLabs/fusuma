#!/usr/bin/env nu
# Synthetic staging controls: no Cargo, devices, Wayland session, or system prefix.
use std/assert
use ../linux-mobile.nu [install-paths desktop-content install-showcase native-linux-target native-build-args]
const SCRIPT = (path self | path dirname | path join '..' linux-mobile.nu)

def rejects [f: closure] { assert (try { do $f; false } catch { true }) }

def main [] {
    # The same host choice must override Cargo's cross-target env/config on all
    # supported Linux shells. It is not a binary or physical-device ABI check.
    let good = {exit_code: 0, stdout: "rustc 1.90.0\nhost: aarch64-unknown-linux-gnu\nrelease: 1.90.0\n"}
    let target = (native-linux-target $good)
    assert equal $target 'aarch64-unknown-linux-gnu'
    let args = (native-build-args $target)
    assert equal ($args | last 2) [--target aarch64-unknown-linux-gnu]
    assert ('--offline' in $args)
    assert ('--locked' in $args)
    assert ('fusuma-platform-desktop/accessibility' in $args)
    let source = (open --raw $SCRIPT)
    assert ($source | str contains 'let target = (native-linux-target $result)')
    assert ($source | str contains 'let args = (native-build-args $target)')
    assert ($source | str contains '^cargo ...$args')
    assert equal (native-linux-target {exit_code: 0, stdout: 'host: armv7-unknown-linux-musleabihf'}) 'armv7-unknown-linux-musleabihf'
    rejects { native-linux-target ($good | upsert exit_code 1) }
    rejects { native-linux-target {exit_code: 0, stdout: 'host: x86_64-apple-darwin'} }
    rejects { native-linux-target {exit_code: 0, stdout: 'release: 1.90.0'} }
    rejects { native-linux-target {exit_code: 0, stdout: "host: aarch64-unknown-linux-gnu\nhost: x86_64-unknown-linux-gnu"} }
    rejects { native-linux-target {exit_code: 0, stdout: 'host: aarch64-unknown-linux-gnu;rm'} }
    rejects { native-linux-target {exit_code: 0, stdout: 'host: aarch64-unknown-linux-gnu.json'} }

    let scratch = (mktemp -d)
    let p = ($scratch | path join local)
    let binary = ($scratch | path join sample)
    'synthetic executable bytes' | save $binary
    let paths = (install-paths $p)
    assert equal ($paths.desktop | path basename) 'org.fusuma.Showcase.desktop'
    assert ((desktop-content $p) | str contains $'Exec=($paths.binary)')
    rejects { install-paths '/' | ignore }
    rejects { install-paths 'relative' | ignore }
    rejects { install-paths '/tmp/bad path' | ignore }
    rejects { install-paths '/tmp/$(command)' | ignore }
    rejects { install-showcase ($scratch | path join 'missing') $p }
    install-showcase $binary $p
    assert equal (open --raw $paths.binary) 'synthetic executable bytes'
    assert equal (open --raw $paths.desktop) (desktop-content $p)
    rejects { install-showcase $binary $p }
    assert equal (open --raw $paths.binary) 'synthetic executable bytes'
    let blocked = ($scratch | path join blocked)
    let blocked_paths = (install-paths $blocked)
    mkdir ($blocked_paths.binary | path dirname)
    ^ln -s ($scratch | path join absent) $blocked_paths.binary
    rejects { install-showcase $binary $blocked }
    assert (not (($scratch | path join absent) | path exists))
    rm -r $scratch
    print 'Linux mobile showcase staging: synthetic controls passed; no app or device run'
}

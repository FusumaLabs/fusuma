#!/usr/bin/env nu
# Synthetic staging controls: no Cargo, devices, Wayland session, or system prefix.
use std/assert
use ../linux-mobile.nu [install-paths desktop-content install-showcase]

def rejects [f: closure] { assert (try { do $f; false } catch { true }) }

def main [] {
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

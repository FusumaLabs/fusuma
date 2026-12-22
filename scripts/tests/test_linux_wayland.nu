#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../mobile/linux_wayland.nu [windows observed-window png-header]

def leaf [pid: int, width: int, height: int] {
    {id: 42, pid: $pid, app_id: 'org.fusuma.Showcase', rect: {width: $width, height: $height}, nodes: [], floating_nodes: []}
}
def root [nodes: list, floating: list = []] { {app_id: null, nodes: $nodes, floating_nodes: $floating} }

def 'test Wayland IPC: exact identity pid and observed geometry' [] {
    let nested = (root [(root [(leaf 123 390 844)])])
    assert equal ((windows $nested) | length) 1
    assert equal (observed-window $nested 123 390 844).id 42
    assert error {|| observed-window $nested 124 390 844 }
    assert error {|| observed-window $nested 123 844 390 }
    assert error {|| observed-window $nested 0 390 844 }
    assert error {|| observed-window (root []) 123 390 844 }
    assert error {|| observed-window (root [(leaf 123 390 844)] [(leaf 123 390 844)]) 123 390 844 }
}

def 'test Wayland IPC: unrelated windows and missing fields fail closed' [] {
    let other = ((leaf 123 390 844) | upsert app_id 'other')
    assert error {|| observed-window (root [$other]) 123 390 844 }
    assert error {|| observed-window (root [((leaf 123 390 844) | reject id)]) 123 390 844 }
    assert error {|| observed-window (root [((leaf 123 390 844) | reject rect)]) 123 390 844 }
}

def 'test Wayland capture: header is not a visual or pixel-content assertion' [] {
    let header = 0x[89 50 4e 47 0d 0a 1a 0a 00 00 00 0d 49 48 44 52 00 00 01 86 00 00 03 4c 08 06 00 00 00 00 00 00 00]
    png-header $header 390 844
    assert error {|| png-header $header 844 390 }
    assert error {|| png-header 0x[] 390 844 }
    assert error {|| png-header (0x[00] ++ ($header | bytes at 1..)) 390 844 }
    assert error {|| png-header ($header | bytes at 0..15) 390 844 }
}
def main [] { run-tests }

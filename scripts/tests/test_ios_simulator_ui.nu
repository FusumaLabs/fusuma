#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/ios_simulator_ui.nu [passed]

const NAME = '-[GalleryUITests.GalleryUITests testKeyboardFocusEditingAndRotation]'

def 'test iOS simulator validator: only a complete named pass counts' [] {
    let good = (["Test Case '" $NAME "' started.\nTest Case '" $NAME "' passed (1.234 seconds).\n** TEST SUCCEEDED **\n"] | str join)
    assert (passed $good)
    assert not (passed '')
    assert not (passed ($good | str replace 'passed' 'skipped'))
    assert not (passed ($good | str replace 'passed' 'failed'))
    assert not (passed ($good | str replace '** TEST SUCCEEDED **' '** TEST FAILED **'))
    assert not (passed $'($good)($good)')
    assert not (passed ($good | str replace $"Test Case '($NAME)' started.\n" ''))
    assert not (passed ($good + "\nTest Case 'unexpected' failed (0.0 seconds)."))
}

def main [] { run-tests }

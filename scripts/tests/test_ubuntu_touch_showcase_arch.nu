#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../../examples/showcase-mobile/ubuntu-touch/showcase/checks.nu [check-manifest]

const SHOWCASE = (path self | path dirname | path join '..' '..' 'examples' 'showcase-mobile' 'ubuntu-touch' 'showcase')

def 'test showcase Click manifest: target architecture is supplied by Clickable' [] {
    let manifest = (open ($SHOWCASE | path join manifest.json))
    check-manifest $manifest
    assert error {|| check-manifest ($manifest | reject architecture) }
    assert error {|| check-manifest ($manifest | update architecture all) }
    assert error {|| check-manifest ($manifest | update architecture amd64) }
    assert error {|| check-manifest ($manifest | update framework ubuntu-sdk-16.04) }
}

def main [] { run-tests }

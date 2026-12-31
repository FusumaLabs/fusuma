#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../visual/gallery_state_inventory.nu [inventory expected-captures]
use ../visual/native_gallery_polish.nu [capture-cases images]
const ROOT = (path self | path dirname | path join '..' '..')

def gallery-source [] { open --raw ($ROOT | path join examples gallery src lib.rs) }

def 'test gallery states: report cross product and honest gaps' [] {
    let rows = (inventory (gallery-source) (images) (capture-cases))
    assert equal ($rows | length) 40
    assert equal ($rows | where status == 'recipe-only' | length) 5
    assert equal ($rows | where status == 'open' | length) 35
    assert equal ($rows | where {|r| $r.state != 'post-selection' and $r.status != 'open' } | length) 0
    assert equal ($rows | where {|r| $r.design == 'Cyberdeck' and $r.viewport == 'narrow' and $r.status != 'open' } | length) 0
    assert equal ($rows | where {|r| $r.design == 'Fusuma' and $r.mode == 'light' and $r.viewport == 'narrow' and $r.status != 'open' } | length) 0
    assert ($rows | where status == 'open' | all {|r| $r.image == null and $r.producer == null })
}

def 'test gallery states: changed missing or ambiguous recipe must be reviewed' [] {
    let src = (gallery-source)
    let captures = (images)
    let producers = (capture-cases)
    assert error {|| inventory $src ($captures | skip 1) $producers }
    assert error {|| inventory $src ($captures | append ($captures | first)) $producers }
    assert error {|| inventory $src ($captures | update 0.width 360) $producers }
    assert error {|| inventory $src ($captures | update 0.design Cyberdeck) $producers }
    assert error {|| inventory $src ($captures | update 0.state hover) $producers }
    assert error {|| inventory $src $captures ($producers | skip 1) }
    assert error {|| inventory $src $captures ($producers | append ($producers | first)) }
}

def 'test gallery states: test declarations cannot silently disappear' [] {
    let src = (gallery-source)
    let producer = ((expected-captures | first | get producer) | str replace 'tests::' '')
    let name = ('    fn ' + $producer + '() {')
    assert error {|| inventory ($src | str replace $name '    fn missing() {') (images) (capture-cases) }
    assert error {|| inventory ($src + "\n" + $name) (images) (capture-cases) }
    let test = ('    #[test]' + "\n" + $name)
    assert error {|| inventory ($src | str replace $test ('    #[ignore]' + "\n" + $name)) (images) (capture-cases) }
}

def main [] { run-tests }

#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/q16_presentation_receipt.nu [verify]

const COMMIT = '1234567890123456789012345678901234567890'
const SCALES = ['100' '125' '150' '175' '200']
const CASES = ['caption_romanian' 'caption_hello' 'body_overhang' 'body_hello' 'title_accent']
const PNG = 0x[89 50 4e 47 0d 0a 1a 0a]

def saved [root: string, name: string, bytes: binary] {
    $bytes | save --raw ($root | path join $name)
    {path: $name, sha256: ($bytes | hash sha256), description: 'synthetic artifact, not a screenshot'}
}

def fixture [] {
    let root = (^mktemp -d | str trim | path expand --strict)
    let lock = ('synthetic lock' | into binary)
    let exe = ('synthetic executable' | into binary)
    let review = {result: pass, reviewer: 'synthetic', notes: 'not evidence'}
    let dim = {width: 320, height: 240}
    let label_artifact = (saved $root label.png ($PNG | bytes add --end (0x[01])))
    let label = {status: compared, theme: synthetic, selected_face: synthetic, direct_reference: $label_artifact, actual_label: $label_artifact, comparison: $label_artifact, comparison_method: 'synthetic only', missing_pixels: 0, inside_differences: 0, review: $review}
    mut displays = {}
    mut labels = {}
    for scale in $SCALES {
        let station = (saved $root $'station-($scale).png' ($PNG | bytes add --end ($'station-($scale)' | into binary)))
        let moving = (saved $root $'moving-($scale).png' ($PNG | bytes add --end ($'moving-($scale)' | into binary)))
        let backing = (saved $root $'backing-($scale).png' ($PNG | bytes add --end ($'backing-($scale)' | into binary)))
        let log = (saved $root $'log-($scale).txt' ($'synthetic log ($scale)' | into binary))
        let d = {status: captured, observed_winit_scale_factor: (($scale | into int) / 100), observed_scale_source: synthetic, os_compositor: synthetic, display_identity: synthetic, physical_display_pixels: $dim, window_physical_pixels: $dim, window_logical_size: $dim, theme_text_scale_percent: 100, capture_method: synthetic, stationary_screen: $station, moving_screen: $moving, backing: $backing, probe_log: $log, visual_review: $review, capture_time_utc: '2026-01-01T00:00:00Z'}
        $displays = ($displays | upsert $scale $d)
        mut set = {}
        for name in $CASES { $set = ($set | upsert $name $label) }
        $labels = ($labels | upsert $scale $set)
    }
    let record = {schema_version: 1, source_commit: $COMMIT, lockfile_sha256: ($lock | hash sha256), executable_sha256: ($exe | hash sha256), build: {command: synthetic, features: [], toolchain: synthetic, target: synthetic, backend: synthetic}, operator: synthetic, font_configuration: synthetic, display_requests: $displays, labels: $labels}
    {root: $root, lock: $lock, exe: $exe, record: $record}
}

def checked [f: record, r: record] {
    verify ($r | to json --raw | into binary) $COMMIT $f.lock $f.exe $f.root
}

def 'test Q16: complete inventory is never presented as acceptance' [] {
    let f = (fixture)
    let got = (checked $f $f.record)
    assert equal $got.state 'structurally-complete-unverified'
    assert equal $got.kind 'self-reported-inventory-only'
    assert equal $got.open []
    rm -r $f.root
}

def 'test Q16: incomplete results remain open' [] {
    let f = (fixture)
    let r = ($f.record | update display_requests."125" {status: unavailable, reason: 'host does not expose this factor'} | update labels."150".body_overhang.review.result not-reviewed | update labels."200".title_accent.missing_pixels 1)
    let got = (checked $f $r)
    assert equal $got.state incomplete
    assert equal ($got.open | length) 3
    assert error {|| checked $f ($r | update display_requests."125".reason ' ') }
    rm -r $f.root
}

def 'test Q16: wrong identity paths bytes scale and duplicates fail closed' [] {
    let f = (fixture)
    let r = $f.record
    assert error {|| verify ($r | to json --raw | into binary) '1234567' $f.lock $f.exe $f.root }
    assert error {|| checked $f ($r | update source_commit ('a' | fill -w 40 -c 'a')) }
    assert error {|| checked $f ($r | update lockfile_sha256 ('0' | fill -w 64 -c '0')) }
    assert error {|| verify ($r | to json --raw | into binary) $COMMIT $f.lock ('changed' | into binary) $f.root }
    assert error {|| checked $f ($r | update display_requests."125".observed_winit_scale_factor 2.0) }
    assert error {|| checked $f ($r | update display_requests."100".moving_screen $r.display_requests."100".stationary_screen) }
    assert error {|| checked $f ($r | update labels."100".body_hello.actual_label.path '../outside.png') }
    assert error {|| checked $f ($r | update labels."100".body_hello.actual_label.sha256 ('0' | fill -w 64 -c '0')) }
    assert error {|| checked $f ($r | update labels."100".body_hello.review.result 'maybe') }
    assert error {|| checked $f ($r | upsert unexpected true) }
    let duplicate = ($r | to json --raw | str replace '"schema_version":1' '"schema_version":1,"schema_version":1')
    assert error {|| verify ($duplicate | into binary) $COMMIT $f.lock $f.exe $f.root }
    'tampered' | save --force ($f.root | path join station-100.png)
    assert error {|| checked $f $r }
    rm -r $f.root
}

def 'test Q16: link and non-PNG capture are rejected' [] {
    let f = (fixture)
    let outside = (^mktemp -d | str trim | path expand --strict)
    $PNG | save --raw ($outside | path join outside.png)
    ^ln -s ($outside | path join outside.png) ($f.root | path join link.png)
    let linked = ($f.record | update display_requests."100".stationary_screen.path link.png | update display_requests."100".stationary_screen.sha256 ($PNG | hash sha256))
    assert error {|| checked $f $linked }
    let not_png = (saved $f.root fake.png ('text' | into binary))
    assert error {|| checked $f ($f.record | update display_requests."100".stationary_screen $not_png) }
    rm -r $f.root $outside
}

def main [] { run-tests }

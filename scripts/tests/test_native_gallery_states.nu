#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../visual/native_gallery_states.nu [captures require-test verify-images run-captures]

def image [width: int, height: int] {
    let prefix = 0x[89 50 4e 47 0d 0a 1a 0a 00 00 00 0d 49 48 44 52]
    let w = ($width | into binary --endian big | bytes at 4..7)
    let h = ($height | into binary --endian big | bytes at 4..7)
    $prefix | bytes add --end $w | bytes add --end $h | bytes add --end 0x[08 06 00 00 00 00 00 00 00]
}

def fixture [] {
    let dir = (^mktemp -d | str trim)
    for row in (captures) { image $row.width $row.height | save --raw ($dir | path join $row.path) }
    $dir
}

def 'test gallery states: fixed inventory and dimensions' [] {
    let root = (fixture)
    let rows = (verify-images $root)
    assert equal ($rows | length) 16
    assert equal ($rows | get design | uniq | sort) [cyberdeck fusuma]
    assert equal ($rows | where state == keyboard-field | length) 8
    assert equal ($rows | where state == disabled-selected-component | length) 4
    assert equal ($rows | where state == selected-hover-tab-component | length) 4
    rm -r $root
}

def 'test gallery states: missing stale malformed and wrong dimensions are refused' [] {
    let root = (fixture)
    let target = ($root | path join (captures | first | get path))
    rm $target
    assert error {|| verify-images $root }
    ^ln -s ($root | path join (captures | get 1.path)) $target
    assert error {|| verify-images $root }
    rm $target
    0x[00] | save --raw $target
    assert error {|| verify-images $root }
    image 1 1 | save --raw --force $target
    assert error {|| verify-images $root }
    rm -r $root
}

def 'test gallery states: exactly one passing named test is required' [] {
    let name = 'gallery_keyboard_field_and_compact_navigation'
    let line = $'test ($name) ... ok'
    require-test {exit_code: 0, stdout: $line} $name
    for stdout in ['running 0 tests', $'($line)\n($line)', ($line | str replace '... ok' '... ignored')] { assert error {|| require-test {exit_code: 0, stdout: $stdout} $name } }
    assert error {|| require-test {exit_code: 1, stdout: $line} $name }
}

def 'test gallery states: fresh output is mandatory' [] {
    let root = (^mktemp -d | str trim)
    let dir = ($root | path join exists)
    mkdir $dir
    assert error {|| run-captures '/not/used' $dir }
    rm -r $root
}

def 'test gallery states: complete fake run rejects missing and zero tests' [] {
    let root = (^mktemp -d | str trim)
    let images = (fixture)
    let exe = ($root | path join fake.nu)
    r##'#!/usr/bin/env nu

def main [name: string, --exact, --nocapture, --test-threads: int] {
    let kind = match $name {
        gallery_keyboard_field_and_compact_navigation => 'keyboard-field'
        toolkit_disabled_selected_segment_state => 'disabled-segment'
        toolkit_selected_tab_hover_state => 'selected-hover-tab'
        _ => { error make {msg: 'unknown test'} }
    }
    let files = (ls $env.FAKE_IMAGES | where {|x| ($x.name | str contains $kind) })
    for f in $files { cp $f.name ($env.FUSUMA_STATE_PNG | path join ($f.name | path basename)) }
    if (($env | get -o FAKE_MODE) == 'missing') and $kind == 'disabled-segment' { rm ($env.FUSUMA_STATE_PNG | path join 'fusuma-dark-disabled-segment.png') }
    if (($env | get -o FAKE_MODE) == 'missing-tab') and $kind == 'selected-hover-tab' { rm ($env.FUSUMA_STATE_PNG | path join 'cyberdeck-dark-selected-hover-tab.png') }
    if (($env | get -o FAKE_MODE) == 'zero') or ((($env | get -o FAKE_MODE) == 'zero-tab') and $kind == 'selected-hover-tab') { print 'running 0 tests' } else { print $'test ($name) ... ok' }
}
'## | save $exe
    ^chmod +x $exe
    let rows = (with-env {FAKE_IMAGES: $images} { run-captures $exe ($root | path join good) })
    assert equal ($rows | length) 16
    assert error {|| with-env {FAKE_IMAGES: $images, FAKE_MODE: missing} { run-captures $exe ($root | path join missing) } }
    assert error {|| with-env {FAKE_IMAGES: $images, FAKE_MODE: zero} { run-captures $exe ($root | path join zero) } }
    assert error {|| with-env {FAKE_IMAGES: $images, FAKE_MODE: missing-tab} { run-captures $exe ($root | path join missing-tab) } }
    assert error {|| with-env {FAKE_IMAGES: $images, FAKE_MODE: zero-tab} { run-captures $exe ($root | path join zero-tab) } }
    rm -r $images
    rm -r $root
}

def main [] { run-tests }

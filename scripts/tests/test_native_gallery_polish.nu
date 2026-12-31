#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../visual/native_gallery_polish.nu [capture-cases images verify-images require-test run-captures]

# Only a structurally plausible IHDR. These files are not decoded images.
def fixture [] {
    let root = (^mktemp -d | str trim)
    for dir in [fusuma cyberdeck responsive] { mkdir ($root | path join $dir) }
    let prefix = 0x[89 50 4e 47 0d 0a 1a 0a 00 00 00 0d 49 48 44 52]
    let tail = 0x[08 06 00 00 00 00 00 00 00]
    for row in (images) {
        let dimensions = if $row.width == 1024 { 0x[00 00 04 00 00 00 02 58] } else { 0x[00 00 01 68 00 00 02 80] }
        $prefix | bytes add --end $dimensions | bytes add --end $tail | save --raw ($root | path join $row.path)
    }
    $root
}

def 'test native polish: inventory labels producers and native viewports' [] {
    let root = (fixture)
    let rows = (verify-images $root)
    assert equal ($rows | length) 5
    assert equal ($rows | get design | uniq | sort) [Cyberdeck Fusuma]
    assert ($rows | all {|r| $r.scale_percent == 100 and $r.state == 'post-selection' and ($r.sha256 | str length) == 64 })
    assert equal ((capture-cases | get test | uniq | length)) 3
    rm -r $root
}

def 'test native polish: missing nonregular truncated wrong size and wrong signature fail' [] {
    let root = (fixture)
    let file = ($root | path join (images | first | get path))
    rm $file
    assert error {|| verify-images $root }
    ^ln -s ($root | path join 'fusuma/fusuma-light-Buttons.png') $file
    assert error {|| verify-images $root }
    rm $file
    0x[89 50 4e 47] | save --raw $file
    assert error {|| verify-images $root }
    0x[89 50 4e 47 0d 0a 1a 0a 00 00 00 0d 49 48 44 52 00 00 00 01 00 00 02 58 08 06 00 00 00 00 00 00 00] | save --raw --force $file
    assert error {|| verify-images $root }
    0x[00 50 4e 47 0d 0a 1a 0a 00 00 00 0d 49 48 44 52 00 00 04 00 00 00 02 58 08 06 00 00 00 00 00 00 00] | save --raw --force $file
    assert error {|| verify-images $root }
    rm -r $root
}

def 'test native polish: exact named passing test is required once' [] {
    let name = (capture-cases | first | get test)
    let line = $'test ($name) ... ok'
    require-test {exit_code: 0, stdout: $line} $name
    for stdout in ['running 0 tests', $'($line)\n($line)', ($line | str replace '... ok' '... ignored'), $'test unrelated_($name) ... ok'] {
        assert error {|| require-test {exit_code: 0, stdout: $stdout} $name }
    }
    assert error {|| require-test {exit_code: 1, stdout: $line} $name }
}

def 'test native polish: fake executable enforces fresh paths selection and produced images' [] {
    let root = (^mktemp -d | str trim)
    let executable = ($root | path join fake.nu)
    let fake = r##'#!/usr/bin/env nu

def main [name: string, --exact, --nocapture, --test-threads: int] {
    if $env.FUSUMA_SHOWCASE_PAGES != 'Buttons' or ('FUSUMA_SHOWCASE_COMFORTABLE' in $env) { exit 3 }
    let dir = $env.FUSUMA_SHOWCASE_PNG
    let kind = ($dir | path basename)
    let pre = 0x[89 50 4e 47 0d 0a 1a 0a 00 00 00 0d 49 48 44 52]
    let tail = 0x[08 06 00 00 00 00 00 00 00]
    let size = if $kind == 'responsive' { 0x[00 00 01 68 00 00 02 80] } else { 0x[00 00 04 00 00 00 02 58] }
    let files = if $kind == 'responsive' { ['r-small-phone-Buttons.png'] } else { [$'($kind)-dark-Buttons.png' $'($kind)-light-Buttons.png'] }
    for file in $files { $pre | bytes add --end $size | bytes add --end $tail | save --raw ($dir | path join $file) }
    if (($env | get -o FAKE_MODE) == 'missing') and $kind == 'responsive' { rm ($dir | path join ($files | first)) }
    if (($env | get -o FAKE_MODE) == 'zero') { print 'running 0 tests' } else { print $'test ($name) ... ok' }
}
'##
    $fake | save $executable
    ^chmod +x $executable
    let existing_empty = ($root | path join existing-empty)
    mkdir $existing_empty
    assert error {|| run-captures $executable $existing_empty }
    let target = ($root | path join good)
    let rows = (with-env {FUSUMA_SHOWCASE_COMFORTABLE: '1'} { run-captures $executable $target })
    assert equal ($rows | length) 5
    assert error {|| run-captures $executable $target }
    assert error {|| with-env {FAKE_MODE: missing} { run-captures $executable ($root | path join missing) } }
    assert error {|| with-env {FAKE_MODE: zero} { run-captures $executable ($root | path join zero) } }
    rm -r $root
}

def main [] { run-tests }

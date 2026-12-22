#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../android.nu [checked validate_archive validate_archive_entries validate_libraries]

const LIB = 'libfusuma_showcase_mobile.so'

def elf [machine: binary] { 0x[7f 45 4c 46 02 01 01 00 00 00 00 00 00 00 00 00 03 00] ++ $machine ++ 0x[00 00 00 00] }

def fixture [] {
    let root = (^mktemp -d | str trim)
    mkdir ($root | path join arm64-v8a) ($root | path join x86_64)
    elf 0x[b7 00] | save ($root | path join arm64-v8a $LIB)
    elf 0x[3e 00] | save ($root | path join x86_64 $LIB)
    $root
}

def 'test Android APK: exact ELF architectures required' [] {
    let root = (fixture)
    assert equal (validate_libraries $root | length) 2
    elf 0x[3e 00] | save -f ($root | path join arm64-v8a $LIB)
    assert error {|| validate_libraries $root }
    0x[7f 45] | save -f ($root | path join arm64-v8a $LIB)
    assert error {|| validate_libraries $root }
    rm -r $root
}

def 'test Android APK: missing and symlink libraries fail' [] {
    let root = (fixture)
    rm ($root | path join arm64-v8a $LIB)
    assert error {|| validate_libraries $root }
    ^ln -s ($root | path join x86_64 $LIB) ($root | path join arm64-v8a $LIB)
    assert error {|| validate_libraries $root }
    rm -r $root
}

def 'test Android APK: exact archive entries and subprocess failures' [] {
    let good = ['AndroidManifest.xml' $'lib/arm64-v8a/($LIB)' $'lib/x86_64/($LIB)']
    validate_archive_entries $good
    for bad in [($good | drop 1) ($good | append 'lib/armeabi-v7a/stale.so') ($good | append $'lib/x86_64/($LIB)')] {
        assert error {|| validate_archive_entries $bad }
    }
    assert error {|| checked 'false' }
}

def 'test Android APK: zip keeps exact verified binary bytes' [] {
    let root = (fixture)
    let staging = ($root | path join lib)
    mkdir $staging
    mv ($root | path join arm64-v8a) ($staging | path join arm64-v8a)
    mv ($root | path join x86_64) ($staging | path join x86_64)
    let paths = (validate_libraries $staging)
    let archive = ($root | path join test.apk)
    cd $root
    checked 'zip' '-q' '-0' $archive $'lib/arm64-v8a/($LIB)' $'lib/x86_64/($LIB)' | ignore
    validate_archive $archive $paths
    elf 0x[b7 00] | bytes replace 0x[03 00] 0x[02 00] | save -f ($paths | first)
    assert error {|| validate_archive $archive $paths }
    cd /tmp
    rm -r $root
}

def main [] { run-tests }

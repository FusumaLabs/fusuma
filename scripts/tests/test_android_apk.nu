#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../android.nu [checked validate_archive validate_archive_entries validate_libraries build_java_dex validate_bridge_manifest apk_build_plan]

const SCRIPT = (path self | path dirname | path join '..' android.nu)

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

# Fake tools emulate only their output layout, never compile or run Java/D8.
def tools [root: string] {
    let javac = ($root | path join fake-javac)
    let d8 = ($root | path join fake-d8)
    '#!/usr/bin/env nu
def --wrapped main [...args: string] {
    if ($env.FAIL_JAVAC? | default "") == "yes" { exit 3 }
    let out = ($args | get ((($args | enumerate | where item == "-d" | first).index) + 1))
    mkdir ($out | path join dev example)
    if ($env.MISSING_CLASS? | default "") != "yes" { 0x[ca fe ba be] | save ($out | path join dev example Entry.class) }
}' | save $javac
    '#!/usr/bin/env nu
def --wrapped main [...args: string] {
    if ($env.FAIL_D8? | default "") == "yes" { exit 4 }
    let out = ($args | get ((($args | enumerate | where item == "--output" | first).index) + 1))
    0x[64 65 78 0a 30 33 35 00 01] | save ($out | path join classes.dex)
    if ($env.EXTRA_DEX? | default "") == "yes" { 0x[00] | save ($out | path join classes2.dex) }
}' | save $d8
    ^chmod +x $javac $d8
    {javac: $javac, d8: $d8}
}

def 'test Android Java bridge: fresh compile and exact archive bytes' [] {
    let root = (fixture)
    let bin = (tools $root)
    let src = ($root | path join src)
    let work = ($root | path join work)
    mkdir $src $work
    'synthetic input' | save ($src | path join Entry.java)
    let dex = (build_java_dex $src 'dev.example.Entry' $work 'synthetic-android.jar' $bin.javac $bin.d8)
    assert equal ($dex | path basename) classes.dex
    assert error {|| build_java_dex $src 'dev.example.Entry' $work 'synthetic-android.jar' $bin.javac $bin.d8 }
    let libs = ($root | path join lib)
    mkdir $libs
    mv ($root | path join arm64-v8a) ($libs | path join arm64-v8a)
    mv ($root | path join x86_64) ($libs | path join x86_64)
    let paths = (validate_libraries $libs)
    cp $dex ($root | path join classes.dex)
    let apk = ($root | path join java.apk)
    cd $root
    checked zip '-q' '-0' $apk $'lib/arm64-v8a/($LIB)' $'lib/x86_64/($LIB)' classes.dex | ignore
    validate_archive $apk $paths --dex $dex
    assert error {|| validate_archive $apk $paths }
    0x[64 65 78 0a 30 33 35 00 02] | save -f $dex
    assert error {|| validate_archive $apk $paths --dex $dex }
    cd /tmp
    rm -r $root
}

def 'test Android Java bridge: rejects partial flags bad outputs and tool failures' [] {
    let partial = (do { ^nu -n $SCRIPT build --java-sources /absent } | complete)
    assert ($partial.exit_code != 0)
    let root = (^mktemp -d | str trim)
    let bin = (tools $root)
    let src = ($root | path join src)
    mkdir $src
    'synthetic input' | save ($src | path join Entry.java)
    for control in [{flag: FAIL_JAVAC, error: 'failed with exit 3'} {flag: MISSING_CLASS, error: 'Java entry class missing'} {flag: FAIL_D8, error: 'failed with exit 4'} {flag: EXTRA_DEX, error: 'exactly one classes.dex'}] {
        let work = ($root | path join $control.flag)
        mkdir $work
        let result = (try {
            with-env { $control.flag: 'yes' } { build_java_dex $src 'dev.example.Entry' $work 'android.jar' $bin.javac $bin.d8 }
            'unexpected success'
        } catch {|err| $err.msg })
        assert ($result | str contains $control.error)
    }
    assert error {|| build_java_dex $src '../Entry' $root 'android.jar' $bin.javac $bin.d8 }
    rm -r $root
}

def 'test Android Java bridge: manifest is explicit and matches activity' [] {
    let root = (^mktemp -d | str trim)
    let manifest = ($root | path join AndroidManifest.xml)
    let good = '<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="dev.dodaitech.fusuma.showcase"><application android:hasCode="true"><activity android:name="dev.example.Entry" android:exported="true"/></application></manifest>'
    $good | save $manifest
    validate_bridge_manifest $manifest dev.example.Entry
    for bad in [($good | str replace 'hasCode="true"' 'hasCode="false"') ($good | str replace 'exported="true"' 'exported="false"') ($good | str replace 'dev.example.Entry' 'dev.example.Other') ($good | str replace 'dev.dodaitech.fusuma.showcase' 'wrong.package')] {
        $bad | save --force $manifest
        assert error {|| validate_bridge_manifest $manifest dev.example.Entry }
    }
    assert error {|| validate_bridge_manifest examples/showcase-mobile/android/AndroidManifest.xml dev.example.Entry }
    rm -r $root
}

def 'test Android editor APK: explicit opt-in binds manifest Java feature and output' [] {
    let default = (apk_build_plan false null null null)
    assert equal $default.java false
    assert equal $default.cargo_features []
    assert equal $default.output fusuma.apk
    let editor = (apk_build_plan true null null null)
    assert $editor.java
    assert equal $editor.cargo_features ['--features' android-editor-bridge]
    assert equal $editor.output fusuma-editor.apk
    assert not ($editor.output == $default.output)
    validate_bridge_manifest $editor.manifest $editor.entry
    assert (($editor.sources | path join dev dodaitech fusuma showcase FusumaInputActivity.java) | path exists)
    assert error {|| apk_build_plan true 'sources' 'dev.example.Entry' 'manifest' }
    assert error {|| apk_build_plan false 'sources' null null }
    let generic = (apk_build_plan false 'sources' 'dev.example.Entry' 'manifest')
    assert equal $generic.cargo_features []
    assert equal $generic.output fusuma.apk
}

def 'test Android Java bridge: dex names are exact' [] {
    let native = ['AndroidManifest.xml' $'lib/arm64-v8a/($LIB)' $'lib/x86_64/($LIB)']
    validate_archive_entries ($native | append classes.dex) --java-bridge
    for bad in [$native ($native | append classes2.dex) ($native | append classes.dex | append classes.dex) ($native | append classes.dex | append classes2.dex) ($native | append classes.dex | append nested/classes.dex)] {
        assert error {|| validate_archive_entries $bad --java-bridge }
    }
    assert error {|| validate_archive_entries ($native | append classes.dex) }
}

def main [] { run-tests }

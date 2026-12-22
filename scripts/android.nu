#!/usr/bin/env nu
# Build and run the showcase NativeActivity. Android SDK/NDK, cargo-ndk,
# Android Rust targets, zip/unzip and an existing debug keystore are required.
# This produces a debug-signed APK, not a release artifact.

const PACKAGE = 'dev.dodaitech.fusuma.showcase'
const OUT = 'target/android'
const LIBRARY = 'libfusuma_showcase_mobile.so'
const ABIS = ['arm64-v8a' 'x86_64']

export def checked [program: string, ...args: string] {
    let r = (^$program ...$args | complete)
    if $r.exit_code != 0 {
        error make {msg: $'($program) failed with exit ($r.exit_code): ($r.stderr)'}
    }
    $r.stdout
}

def sdk [] {
    let from_env = ($env.ANDROID_HOME? | default ($env.ANDROID_SDK_ROOT? | default ''))
    let candidates = ([$from_env ($nu.home-dir | path join Library/Android/sdk) ($nu.home-dir | path join Android/Sdk)] | where {|p| $p != '' and ($p | path exists)})
    if ($candidates | is-empty) { error make {msg: 'Android SDK not found; set ANDROID_HOME'} }
    $candidates.0 | path expand --strict
}

def newest [dir: string] {
    if not ($dir | path exists) { error make {msg: $'Android SDK directory not found: ($dir)'} }
    let entries = (ls $dir | where type == dir | get name | sort --natural)
    if ($entries | is-empty) { error make {msg: $'No installed versions in ($dir)'} }
    $entries | last
}

# Validate the actual generated libraries before ZIP packaging: ELF64 little-endian,
# e_machine AArch64 (183) or x86_64 (62). A wrong-target .so must not enter the APK.
export def validate_libraries [lib_dir: string] {
    let paths = ($ABIS | each {|abi| $lib_dir | path join $abi $LIBRARY })
    for i in 0..1 {
        let path = $paths | get $i
        if not ($path | path exists) { error make {msg: $'Missing Android library: ($path)'} }
        let meta = (ls --full-paths $path | first)
        if $meta.type != 'file' { error make {msg: $'Android library is not a regular file: ($path)'} }
        let data = (open --raw $path | into binary)
        if ($data | bytes length) < 20 { error make {msg: $'Truncated ELF: ($path)'} }
        let machine = if $i == 0 { 0x[b7 00] } else { 0x[3e 00] }
        if ($data | bytes at 0..5) != 0x[7f 45 4c 46 02 01] or ($data | bytes at 18..19) != $machine {
            error make {msg: $'Wrong ELF class, byte order or machine: ($path)'}
        }
    }
    $paths
}

# Require the archive to contain exactly our two libraries, with no stale or
# unexpected native ABI files. Resources from aapt2 may appear alongside them.
export def validate_archive_entries [entries: list<string>] {
    let native = ($entries | where {|e| ($e | str starts-with 'lib/') and not ($e | str ends-with '/') } | sort)
    let expected = ($ABIS | each {|abi| $'lib/($abi)/($LIBRARY)' } | sort)
    if $native != $expected { error make {msg: $'Unexpected APK native entries: ($native | to nuon)'} }
}

# Check both names and actual uncompressed bytes, including after signing.
export def validate_archive [archive: string, libs: list<string>] {
    if ($libs | length) != ($ABIS | length) { error make {msg: 'Both source libraries are required'} }
    validate_archive_entries ((checked unzip '-Z' '-1' $archive) | lines)
    for i in 0..1 {
        let entry = $'lib/($ABIS | get $i)/($LIBRARY)'
        let archived_hash = (checked unzip '-p' $archive $entry | into binary | hash sha256)
        let source_hash = (open --raw ($libs | get $i) | into binary | hash sha256)
        if $archived_hash != $source_hash { error make {msg: $'APK native library changed: ($entry)'} }
    }
}

def "main build" [] {
    let sdk = (sdk)
    let ndk = if ($env.ANDROID_NDK_HOME? | default '' | is-not-empty) { $env.ANDROID_NDK_HOME } else { newest ($sdk | path join ndk) }
    let tools = (newest ($sdk | path join build-tools))
    let platforms = (ls ($sdk | path join platforms) | where type == dir | get name | sort --natural | where {|p| ($p | path join android.jar | path exists)})
    if ($platforms | is-empty) { error make {msg: 'No installed Android platform android.jar'} }
    let platform = ($platforms | last)
    let key = ($nu.home-dir | path join .android debug.keystore)
    if not ($key | path exists) { error make {msg: $'Debug keystore not found: ($key)'} }
    mkdir $OUT
    let out = ($OUT | path expand --strict)
    # Fresh directory prevents stale .so files from an earlier ABI build being packaged.
    let work = (checked mktemp '-d' '-p' $out 'fusuma-apk.XXXXXXXX' | str trim)
    let lib = ($work | path join lib)
    print $'Android staging directory: ($work)'
    with-env {ANDROID_NDK_HOME: $ndk} {
        checked cargo ndk '-t' arm64-v8a '-t' x86_64 '-o' $lib build '--locked' '--offline' '--jobs' 2 '--release' '-p' fusuma-showcase-mobile | ignore
    }
    let libs = (validate_libraries $lib)
    let unsigned = ($work | path join unsigned.apk)
    checked ($tools | path join aapt2) link '-o' $unsigned '--manifest' examples/showcase-mobile/android/AndroidManifest.xml '-I' ($platform | path join android.jar) '--min-sdk-version' 26 '--target-sdk-version' 34 | ignore
    # Add only the two verified libraries, stored uncompressed under Android's lib/<abi>/ path.
    cd $work
    checked zip '-q' '-0' $unsigned ...($ABIS | each {|abi| $'lib/($abi)/($LIBRARY)' }) | ignore
    validate_archive $unsigned $libs
    let aligned = ($work | path join aligned.apk)
    let signed = ($work | path join fusuma.apk)
    # Current Android devices may use 16 KiB memory pages. Require a build-tools
    # zipalign that can align uncompressed shared objects for those devices.
    checked ($tools | path join zipalign) '-f' '-P' 16 4 $unsigned $aligned | ignore
    checked ($tools | path join apksigner) sign '--ks' $key '--ks-pass' pass:android '--out' $signed $aligned | ignore
    checked ($tools | path join apksigner) verify '--verbose' $signed | ignore
    checked ($tools | path join zipalign) '-c' '-P' 16 4 $signed | ignore
    validate_archive $signed $libs
    mv --force $signed ($out | path join fusuma.apk)
    print $'Built debug-signed ($out | path join fusuma.apk); retained intermediate files in ($work)'
}

def "main run" [] {
    main build
    let adb = ((sdk) | path join platform-tools adb)
    checked $adb install '-r' $'($OUT)/fusuma.apk' | print
    checked $adb shell am start '-n' $'($PACKAGE)/android.app.NativeActivity' | print
}

def "main shot" [] {
    let adb = ((sdk) | path join platform-tools adb)
    let result = (^$adb exec-out screencap '-p' | complete)
    if $result.exit_code != 0 { error make {msg: $'screencap failed: ($result.stderr)'} }
    $result.stdout | into binary | save -f /tmp/fusuma-android.png
    print 'saved /tmp/fusuma-android.png; this may show another foreground app'
}

def "main log" [] {
    let adb = ((sdk) | path join platform-tools adb)
    checked $adb logcat '-d' '-s' fusuma:V RustStdoutStderr:V AndroidRuntime:E | print
}

def main [] { help main }

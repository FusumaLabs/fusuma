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
export def validate_archive_entries [entries: list<string>, --java-bridge] {
    let dex = ($entries | where {|e| $e =~ '(^|/)classes([0-9]*)\.dex$' } | sort)
    let expected_dex = if $java_bridge { ['classes.dex'] } else { [] }
    if $dex != $expected_dex { error make {msg: $'Unexpected APK dex entries: ($dex | to nuon)'} }
    let native = ($entries | where {|e| ($e | str starts-with 'lib/') and not ($e | str ends-with '/') } | sort)
    let expected = ($ABIS | each {|abi| $'lib/($abi)/($LIBRARY)' } | sort)
    if $native != $expected { error make {msg: $'Unexpected APK native entries: ($native | to nuon)'} }
}

# Check both names and actual uncompressed bytes, including after signing.
export def validate_archive [archive: string, libs: list<string>, --dex: string] {
    if ($libs | length) != ($ABIS | length) { error make {msg: 'Both source libraries are required'} }
    let entries = ((checked unzip '-Z' '-1' $archive) | lines)
    if $dex == null { validate_archive_entries $entries } else {
        validate_archive_entries $entries --java-bridge
        let actual = (checked unzip '-p' $archive classes.dex | into binary | hash sha256)
        let expected = (open --raw $dex | into binary | hash sha256)
        if $actual != $expected { error make {msg: 'APK classes.dex changed'} }
    }
    for i in 0..1 {
        let entry = $'lib/($ABIS | get $i)/($LIBRARY)'
        let archived_hash = (checked unzip '-p' $archive $entry | into binary | hash sha256)
        let source_hash = (open --raw ($libs | get $i) | into binary | hash sha256)
        if $archived_hash != $source_hash { error make {msg: $'APK native library changed: ($entry)'} }
    }
}

# The explicit bridge manifest must opt into Java and declare the compiled activity.
# XML source checking is not a substitute for validating the final binary manifest.
export def validate_bridge_manifest [manifest: string, entry: string] {
    let xml = (open --raw $manifest | from xml)
    if $xml.tag != 'manifest' or ($xml.attributes | get -o package) != $PACKAGE { error make {msg: 'Bridge manifest package mismatch'} }
    let apps = ($xml.content | where tag == application)
    if ($apps | length) != 1 or ($apps.0.attributes | get -o hasCode) != 'true' { error make {msg: 'Bridge manifest must explicitly enable Java code'} }
    let activities = ($apps.0.content | where tag == activity | where {|a| ($a.attributes | get -o name) == $entry })
    if ($activities | length) != 1 or ($activities.0.attributes | get -o exported) != 'true' { error make {msg: 'Bridge activity missing, duplicate, or not exported'} }
}

# Compile only an explicitly selected source tree; no bridge is enabled by default.
# Verify the named entry class was generated and D8 emitted exactly one fresh dex.
export def build_java_dex [sources: string, entry: string, work: string, android_jar: string, javac: string, d8: string] {
    if not ($entry =~ '^[A-Za-z_$][A-Za-z0-9_$]*(\.[A-Za-z_$][A-Za-z0-9_$]*)+$') {
        error make {msg: 'Entry must be a fully qualified Java class name'}
    }
    let src = ($sources | path expand --strict)
    if (ls --directory $src | first | get type) != 'dir' { error make {msg: 'Java source root must be a directory'} }
    let all = (glob ($src | path join '**' '*'))
    for path in $all {
        if (ls --directory $path | first | get type) == 'symlink' { error make {msg: $'Java source symlink rejected: ($path)'} }
    }
    let java = ($all | where {|p| ($p | str ends-with '.java') and ((ls --directory $p | first | get type) == 'file')} | sort)
    if ($java | is-empty) { error make {msg: 'No Java bridge sources found'} }
    let classes = ($work | path join java-classes)
    let dexdir = ($work | path join java-dex)
    if ($classes | path exists) or ($dexdir | path exists) { error make {msg: 'Java staging must be fresh'} }
    mkdir $classes $dexdir
    checked $javac '--release' 8 '-classpath' $android_jar '-d' $classes ...$java | ignore
    let entry_path = ($classes | path join $'(($entry | str replace --all "." "/")).class')
    if not ($entry_path | path exists) or (ls --directory $entry_path | first | get type) != 'file' { error make {msg: $'Java entry class missing: ($entry)'} }
    let class_files = (glob ($classes | path join '**' '*.class') | sort)
    if ($class_files | is-empty) { error make {msg: 'javac produced no classes'} }
    checked $d8 '--min-api' 26 '--lib' $android_jar '--output' $dexdir ...$class_files | ignore
    let output = (ls --full-paths $dexdir)
    if ($output | length) != 1 or $output.0.type != 'file' or ($output.0.name | path basename) != 'classes.dex' {
        error make {msg: 'D8 must produce exactly one classes.dex'}
    }
    let dex = $output.0.name
    let bytes = (open --raw $dex | into binary)
    if ($bytes | bytes length) < 8 or ($bytes | bytes at 0..3) != 0x[64 65 78 0a] or ($bytes | bytes at 7..7) != 0x[00] {
        error make {msg: 'D8 output is not a dex file'}
    }
    $dex
}

# A named opt-in ties the Java entry point and manifest to the matching Rust JNI
# feature and a separate output. Generic Java packaging remains independent.
export def apk_build_plan [editor_bridge: bool, java_sources: any, java_entry: any, bridge_manifest: any] {
    let generic = ($java_sources != null or $java_entry != null or $bridge_manifest != null)
    if $editor_bridge and $generic {
        error make {msg: '--editor-bridge cannot be combined with generic Java bridge options'}
    }
    if $generic and ($java_sources == null or $java_entry == null or $bridge_manifest == null) {
        error make {msg: 'Java bridge requires --java-sources, --java-entry and --bridge-manifest together'}
    }
    if $editor_bridge {
        {
            java: true
            sources: 'examples/showcase-mobile/android/java'
            entry: 'dev.dodaitech.fusuma.showcase.FusumaInputActivity'
            manifest: 'examples/showcase-mobile/android/AndroidManifest.input.xml'
            cargo_features: ['--features' 'android-editor-bridge']
            output: 'fusuma-editor.apk'
        }
    } else if $generic {
        {java: true, sources: $java_sources, entry: $java_entry, manifest: $bridge_manifest, cargo_features: [], output: 'fusuma.apk'}
    } else {
        {java: false, sources: null, entry: null, manifest: 'examples/showcase-mobile/android/AndroidManifest.xml', cargo_features: [], output: 'fusuma.apk'}
    }
}

def "main build" [--editor-bridge, --java-sources: string, --java-entry: string, --bridge-manifest: string] {
    let plan = (apk_build_plan $editor_bridge $java_sources $java_entry $bridge_manifest)
    let bridge = $plan.java
    let manifest = ($plan.manifest | path expand --strict)
    if $bridge { validate_bridge_manifest $manifest $plan.entry }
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
        checked cargo ndk '-t' arm64-v8a '-t' x86_64 '-o' $lib build '--locked' '--offline' '--jobs' 2 '--release' '-p' fusuma-showcase-mobile ...$plan.cargo_features | ignore
    }
    let libs = (validate_libraries $lib)
    let dex = if $bridge {
        let result = (build_java_dex $plan.sources $plan.entry $work ($platform | path join android.jar) 'javac' ($tools | path join d8))
        cp $result ($work | path join classes.dex)
        $work | path join classes.dex
    } else { null }
    let unsigned = ($work | path join unsigned.apk)
    checked ($tools | path join aapt2) link '-o' $unsigned '--manifest' $manifest '-I' ($platform | path join android.jar) '--min-sdk-version' 26 '--target-sdk-version' 34 | ignore
    # Add only the two verified libraries, stored uncompressed under Android's lib/<abi>/ path.
    cd $work
    checked zip '-q' '-0' $unsigned ...($ABIS | each {|abi| $'lib/($abi)/($LIBRARY)' }) | ignore
    if $bridge {
        checked zip '-q' '-0' $unsigned 'classes.dex' | ignore
        validate_archive $unsigned $libs --dex $dex
    } else { validate_archive $unsigned $libs }
    let aligned = ($work | path join aligned.apk)
    let signed = ($work | path join fusuma.apk)
    # Current Android devices may use 16 KiB memory pages. Require a build-tools
    # zipalign that can align uncompressed shared objects for those devices.
    checked ($tools | path join zipalign) '-f' '-P' 16 4 $unsigned $aligned | ignore
    checked ($tools | path join apksigner) sign '--ks' $key '--ks-pass' pass:android '--out' $signed $aligned | ignore
    checked ($tools | path join apksigner) verify '--verbose' $signed | ignore
    checked ($tools | path join zipalign) '-c' '-P' 16 4 $signed | ignore
    if $bridge { validate_archive $signed $libs --dex $dex } else { validate_archive $signed $libs }
    mv --force $signed ($out | path join $plan.output)
    print $'Built debug-signed ($out | path join $plan.output); retained intermediate files in ($work)'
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

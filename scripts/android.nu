#!/usr/bin/env nu
# The showcase as an Android app: `nu scripts/android.nu build` makes target/android/fusuma.apk (arm64 and x86_64),
# `run` also installs it on the connected device or emulator and starts it, `shot` saves a screenshot, `log` shows its log.
# Needs the Android SDK (ANDROID_HOME, default ~/Library/Android/sdk or ~/Android/Sdk), its NDK, cargo-ndk and the Rust
# targets aarch64-linux-android and x86_64-linux-android.

const PACKAGE = "dev.dodaitech.fusuma.showcase"
const OUT = "target/android"

def sdk [] {
    let from_env = ($env.ANDROID_HOME? | default ($env.ANDROID_SDK_ROOT? | default ""))
    [$from_env ($nu.home-dir | path join Library/Android/sdk) ($nu.home-dir | path join Android/Sdk)]
        | where { |p| $p != "" and ($p | path exists) } | first
}

def newest [dir: string] { ls $dir | where type == dir | get name | sort | last }

# Builds the library for the two ABIs and packs it into a signed APK.
def "main build" [] {
    let sdk = (sdk)
    let ndk = ($env.ANDROID_NDK_HOME? | default (newest ($sdk | path join ndk)))
    let tools = (newest ($sdk | path join build-tools))
    let platform = (ls ($sdk | path join platforms) | get name | sort | where { |p| ($p | path join android.jar | path exists) } | last)
    with-env { ANDROID_NDK_HOME: $ndk } {
        ^cargo ndk -t arm64-v8a -t x86_64 -o $"($OUT)/jniLibs" build --release -p fusuma-showcase-mobile
    }
    let unsigned = $"($OUT)/unsigned.apk"
    ^($tools | path join aapt2) link -o $unsigned --manifest examples/showcase-mobile/android/AndroidManifest.xml -I ($platform | path join android.jar) --min-sdk-version 26 --target-sdk-version 34
    # The libraries go in uncompressed (the system maps them) and the zip is aligned, then signed with the debug key.
    cd $OUT
    ^zip -q -r -0 unsigned.apk jniLibs
    ^zip -q -d unsigned.apk "jniLibs/*/.DS_Store" | ignore
    ^python3 -c "
import zipfile, shutil
src = zipfile.ZipFile('unsigned.apk')
out = zipfile.ZipFile('moved.apk', 'w')
for i in src.infolist():
    name = i.filename.replace('jniLibs/', 'lib/', 1) if i.filename.startswith('jniLibs/') else i.filename
    c = zipfile.ZIP_STORED if name.startswith('lib/') or name == 'resources.arsc' else zipfile.ZIP_DEFLATED
    out.writestr(zipfile.ZipInfo(name, i.date_time), src.read(i), c)
out.close()
"
    ^($tools | path join zipalign) -f -p 4 moved.apk aligned.apk
    ^($tools | path join apksigner) sign --ks ($nu.home-dir | path join .android/debug.keystore) --ks-pass pass:android --out fusuma.apk aligned.apk
    rm unsigned.apk moved.apk aligned.apk
    print $"built ($OUT)/fusuma.apk"
}

# Builds, installs and starts the app on the connected device or emulator.
def "main run" [] {
    main build
    let adb = ((sdk) | path join platform-tools adb)
    ^$adb install -r $"($OUT)/fusuma.apk"
    ^$adb shell am start -n $"($PACKAGE)/android.app.NativeActivity"
}

# Saves what the device shows to /tmp/fusuma-android.png.
def "main shot" [] {
    let adb = ((sdk) | path join platform-tools adb)
    ^$adb exec-out screencap -p | save -f /tmp/fusuma-android.png
    print "saved /tmp/fusuma-android.png"
}

# The app's log (Rust `log` goes to the tag `fusuma`).
def "main log" [] {
    let adb = ((sdk) | path join platform-tools adb)
    ^$adb logcat -d -s fusuma:V RustStdoutStderr:V AndroidRuntime:E
}

def main [] { help main }

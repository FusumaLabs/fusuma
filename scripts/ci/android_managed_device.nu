#!/usr/bin/env nu
# Only on an owner-authorized, disposable Linux x86_64 runner with KVM and an
# offline-provisioned Android SDK + Gradle cache. Never used for untrusted PRs.
const TEST = 'actualImeComposesDeletesCommitsAndRotates'
const CLASS = 'org.fusuma.integration.NativeEditorTest'
const PROJECT = 'examples/showcase-mobile/android/integration'

export def check-report [path: string] {
    let suite = (open --raw $path | from xml)
    if $suite.tag != 'testsuite' { error make {msg: 'not a JUnit testsuite'} }
    let a = $suite.attributes
    if ($a | get -o tests) != '1' or ($a | get -o failures) != '0' or ($a | get -o errors) != '0' or ($a | get -o skipped) != '0' {
        error make {msg: 'instrumentation did not report exactly one passing test'}
    }
    let cases = ($suite.content | default [] | where tag == testcase)
    if ($cases | length) != 1 or ($cases.0.attributes | get -o classname) != $CLASS or ($cases.0.attributes | get -o name) != $TEST {
        error make {msg: 'expected exact native IME instrumentation test'}
    }
    if ($cases.0.content? | default [] | where {|x| $x.tag in [failure error skipped] } | is-not-empty) {
        error make {msg: 'native IME test failed or skipped'}
    }
}

def main [--apk: path, --sha: string, --taps: string] {
    if $nu.os-info.name != 'linux' { error make {msg: 'native Linux KVM runner required'} }
    let arch = (^uname -m | str trim)
    if $arch != 'x86_64' or not ('/dev/kvm' | path exists) { error make {msg: 'x86_64 and /dev/kvm required'} }
    if $sha !~ '^[0-9a-f]{40}$' or (^git rev-parse HEAD | str trim) != $sha { error make {msg: 'exact checkout SHA required'} }
    if $taps !~ '^[0-9]+:[0-9]+(,[0-9]+:[0-9]+)*$' { error make {msg: 'verified pixel tap plan required'} }
    if not ($apk | path exists) or (ls --directory $apk | first | get type) != 'file' { error make {msg: 'bridge APK required'} }
    let apk_abs = ($apk | path expand --strict)
    let hash = (open --raw $apk_abs | hash sha256)
    let build = ($PROJECT | path join app build)
    if ($build | path exists) { error make {msg: 'fresh integration build directory required; refusing stale results'} }
    with-env {FUSUMA_EDITOR_APK: $apk_abs FUSUMA_EDITOR_APK_SHA256: $hash FUSUMA_EDITOR_TAPS: $taps} {
        let result = (do { ^gradle --no-daemon --offline -p $PROJECT :app:phoneApi35DebugAndroidTest } | complete)
        print $result.stdout
        if $result.exit_code != 0 { error make {msg: $'managed device instrumentation failed: ($result.stderr)'} }
    }
    if (open --raw $apk_abs | hash sha256) != $hash { error make {msg: 'APK changed during test'} }
    let reports = (glob ($build | path join outputs '**' 'TEST-*.xml'))
    if ($reports | length) != 1 { error make {msg: $'expected one fresh instrumentation XML, found ($reports | length)'} }
    check-report $reports.0
    print $'PASS native Android test on exact source ($sha), APK sha256 ($hash)'
}

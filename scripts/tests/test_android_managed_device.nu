#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/android_managed_device.nu [check-report]
const ROOT = (path self | path dirname | path join '..' '..')

def 'test Android managed device asserts runtime API 35 before APK installation' [] {
    let java = (open --raw ($ROOT | path join examples showcase-mobile android integration app src androidTest java org fusuma integration NativeEditorTest.java))
    let build = (open --raw ($ROOT | path join examples showcase-mobile android integration app build.gradle.kts))
    let driver = (open --raw ($ROOT | path join scripts ci android_managed_device.nu))
    let parts = ($java | split row '@Test public void actualImeComposesDeletesCommitsAndRotates() throws Exception {')
    assert equal ($parts | length) 2
    let before_install = ($parts.1 | split row 'String oldIme =')
    assert equal ($before_install | length) 2
    let guard = 'assertEquals("managed-device API must be 35", 35, android.os.Build.VERSION.SDK_INT);'
    assert equal ($before_install.0 | split row $guard | length) 2
    assert ($build | str contains 'managedDevices.localDevices.create("phoneApi35")')
    assert ($build | str contains 'apiLevel = 35')
    assert ($driver | str contains ':app:phoneApi35DebugAndroidTest')
}

def 'test Android managed device report rejects zero skipped failed duplicate and wrong tests' [] {
    let tmp = (mktemp -d | str trim)
    let report = ($tmp | path join report.xml)
    let good = '<testsuite tests="1" failures="0" errors="0" skipped="0"><testcase classname="org.fusuma.integration.NativeEditorTest" name="actualImeComposesDeletesCommitsAndRotates" /></testsuite>'
    $good | save $report
    check-report $report
    for bad in [
        ($good | str replace 'tests="1"' 'tests="0"')
        ($good | str replace 'failures="0"' 'failures="1"')
        ($good | str replace 'skipped="0"' 'skipped="1"')
        ($good | str replace 'errors="0"' 'errors="1"')
        ($good | str replace 'actualImeComposesDeletesCommitsAndRotates' 'otherTest')
        ($good | str replace '/></testsuite>' '><skipped/></testcase></testsuite>')
        ($good | str replace '</testsuite>' '<testcase classname="org.fusuma.integration.NativeEditorTest" name="actualImeComposesDeletesCommitsAndRotates" /></testsuite>')
    ] {
        $bad | save -f $report
        assert error {|| check-report $report }
    }
    rm -r $tmp
}
def main [] { run-tests }

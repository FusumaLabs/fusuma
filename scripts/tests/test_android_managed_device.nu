#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/android_managed_device.nu [check-report]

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

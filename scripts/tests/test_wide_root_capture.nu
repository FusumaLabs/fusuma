#!/usr/bin/env nu
use ../layout-browser/wide-root-capture.nu [verify require-test]

def dom [d: record] { $'<pre id="result" data-state="done">($d | to json -r)</pre>' }
def rejects [f: closure] { if (try { do $f; false } catch { true }) != true { error make {msg: 'expected rejection'} } }
let good = {ua: 'Mozilla/5.0 HeadlessChrome/140.0' dpr: 1 child_count: 37 steps: [
    {row_span: 2 root: [0 0 200 30] crossing: [150 0 20 20] follower: [170 10 10 10]}
    {row_span: 1 root: [0 0 200 30] crossing: [150 0 20 10] follower: [150 10 10 10]}
    {row_span: 2 root: [0 0 200 30] crossing: [150 0 20 20] follower: [170 10 10 10]}
]}
verify (dom $good) | ignore
rejects { verify ((dom $good) | str replace '170' '150') }
rejects { verify (dom ($good | upsert dpr 2)) }
rejects { verify (dom ($good | upsert child_count 36)) }
rejects { verify ((dom $good) + (dom $good)) }
rejects { verify ((dom $good) | str replace 'done' 'waiting') }
rejects { verify (dom ($good | upsert steps [])) }
let ok = {exit_code: 0 stdout: 'test tree::extended_tree_tests::regression_wide_row_span_needs_state_in_every_walk ... ok\ntest result: ok. 1 passed; 0 failed;' stderr: ''}
require-test $ok
rejects { require-test ($ok | upsert stdout 'test result: ok. 0 passed; 0 failed;') }
rejects { require-test ($ok | upsert exit_code 1) }
print 'wide root browser verifier: synthetic positive and negative controls passed'

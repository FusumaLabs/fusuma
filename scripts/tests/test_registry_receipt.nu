#!/usr/bin/env nu
# Pure Nu fixtures. Creates unique, tiny /tmp/sumie fixtures; never cleans others' data.
use std/assert
use runner.nu *
use ../registry/receipt.nu [strict-json recheck-receipt assert-fresh-output verify-input recheck-input stat-arguments]


def rejected [body: closure] {
    try { do $body | ignore; false } catch { true }
}

def rejection-message [body: closure] {
    try { do $body | ignore; '' } catch {|err| $err.msg }
}

def 'test registry output: stat arguments use OS identity and fail closed' [] {
    assert equal (stat-arguments 'linux') ['-c' '%d:%i' '--']
    for os in ['macos' 'freebsd' 'openbsd' 'netbsd'] {
        assert equal (stat-arguments $os) ['-f' '%d:%i' '--']
    }
    for os in ['Ubuntu' 'windows' 'unknown'] {
        assert (rejected { stat-arguments $os })
    }
    # The pure dispatch test alone would not catch wiring it to sys host.name.
    let source = (open --raw ($env.CURRENT_FILE | path dirname | path join '../registry/receipt.nu'))
    assert ($source | str contains 'let args = (stat-arguments $nu.os-info.name)')
}

def fixture [] {
    let root = ($'/tmp/sumie/registry-nu-fixture-(random uuid)')
    let registry = ($root | path join 'Registry')
    mkdir ($registry | path join 'nested')
    {root: $root, registry: $registry}
}

def link [target: path, dest: path] {
    let result = (do { ^ln -s $target $dest } | complete)
    assert equal $result.exit_code 0
}

def 'test registry strict json: preserves valid bytes' [] {
    let raw = ("{\r\n  \"name\": \"candidate\", \"values\": [1, {\"name\": \"nested\"}]\r\n}\r\n" | into binary)
    let receipt = (strict-json $raw)
    assert equal $receipt.bytes $raw
    assert equal $receipt.value.name 'candidate'
    assert equal $receipt.value.values.1.name 'nested'
}

def 'test registry strict json: top-level duplicate' [] {
    let data = (r#'{"name": 1, "name": 2}'# | into binary)
    assert (rejected { strict-json $data })
}

def 'test registry strict json: nested and escaped duplicate' [] {
    let fixtures = [
        r#'{"child":{"a":1,"\u0061":2}}'#
        r#'{"children":[{"good":true},{"x":0,"x":1}]}'#
        r#'{"\ud83d\ude00":1,"😀":2}'#
        r#'{"a\"b":1,"a\u0022b":2}'#
        r#'{"a\\b":1,"a\u005cb":2}'#
        r#'{"é":1,"e\u0301":2}'#
        r#'{"":1,"":2}'#
    ]
    for json in $fixtures {
        let data = ($json | into binary)
        assert (rejected { strict-json $data })
    }
}

def 'test registry strict json: repeated names in different objects are legal' [] {
    let data = (r#'{"a":{"x":1},"b":{"x":2},"array":[{"x":3},{"x":4}]}'# | into binary)
    let result = (strict-json $data)
    assert equal $result.value.b.x 2
}

def 'test registry strict json: strings containing syntax are not keys' [] {
    let data = (r#'{"text":"\\\"x\\\": { } [ ]","other":"x"}'# | into binary)
    let result = (strict-json $data)
    assert equal $result.value.other 'x'
}

def 'test registry strict json: rejects invalid utf8 even inside string' [] {
    let data = 0x[7b 22 6b 22 3a 22 ff 22 7d]
    assert (rejected { strict-json $data })
}

def 'test registry strict json: rejects malformed json' [] {
    for text in [r#'{"x":1,}'# r#'{"x": NaN}'# r#'{"x":}'# r#'{} {}'#] {
        let data = ($text | into binary)
        assert (rejected { strict-json $data })
    }
}

def 'test registry receipt: exact bytes required on recheck' [] {
    let original = (r#'{"revision":"abc","version":"1.0.0"}'# | into binary)
    let reordered = (r#'{ "revision": "abc", "version": "1.0.0" }'# | into binary)
    let receipt = (strict-json $original)
    assert equal (recheck-receipt $receipt $original).bytes $original
    assert (rejected { recheck-receipt $receipt $reordered })
}

def 'test registry output: sibling is allowed and input is unchanged' [] {
    let f = (fixture)
    let output = ($f.root | path join 'output')
    let result = (assert-fresh-output $output $f.registry)
    assert equal $result ($output | path expand --no-symlink)
    assert (not ($output | path exists -n))
}

def 'test registry output: equal, descendant and existing rejected' [] {
    let f = (fixture)
    for output in [$f.registry ($f.registry | path join 'nested' 'new') ($f.root | path join 'existing')] {
        if ($output | path basename) == 'existing' { mkdir $output }
        assert (rejected { assert-fresh-output $output $f.registry })
    }
}

def 'test registry output: symlink ancestor into registry rejected' [] {
    let f = (fixture)
    let alias = ($f.root | path join 'alias')
    link ($f.registry | path join 'nested') $alias
    let output = ($alias | path join 'new' 'child')
    assert ((rejection-message { assert-fresh-output $output $f.registry }) | str contains 'output is at or below input registry')
    assert (not ($output | path exists -n))
}

def 'test registry output: outside symlink allowed, non-directory parent rejected' [] {
    let f = (fixture)
    let outside = ($f.root | path join 'outside')
    mkdir $outside
    let alias = ($f.root | path join 'outside-alias')
    link $outside $alias
    let output = ($alias | path join 'new')
    assert equal (assert-fresh-output $output $f.registry) ($output | path expand --no-symlink)
    let file = ($f.root | path join 'file')
    'content' | save --raw $file
    assert (rejected { assert-fresh-output ($file | path join 'child') $f.registry })
}

def 'test registry output: dangling output and ancestor rejected' [] {
    let f = (fixture)
    let alias = ($f.root | path join 'dangling')
    link ($f.root | path join 'missing') $alias
    assert (rejected { assert-fresh-output $alias $f.registry })
    assert (rejected { assert-fresh-output ($alias | path join 'new') $f.registry })
}

def 'test registry output: actual case-insensitive alias rejected' [] {
    let f = (fixture)
    let alias = ($f.root | path join 'REGISTRY')
    if ($alias | path exists) {
        assert ((rejection-message { assert-fresh-output ($alias | path join 'nested' 'new') $f.registry }) | str contains 'output is at or below input registry')
    } else {
        print 'case-insensitive filesystem unavailable: fixture skipped'
    }
}

def 'test registry output: parent traversal rejected' [] {
    let f = (fixture)
    let tricky = ($f.registry | path join 'nested' '..' 'new')
    let external = ($f.root | path join 'elsewhere' '..' 'new')
    assert (rejected { assert-fresh-output $tricky $f.registry })
    assert (rejected { assert-fresh-output $external $f.registry })
}

def 'test registry verify: validates acceptance and retains bytes across recheck' [] {
    let f = (fixture)
    let receipt_path = ($f.root | path join 'approval.json')
    let revision = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'
    let commit = 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb'
    let raw = ({source_revision: $revision, version: '1.2.3', accepted_commits: [$commit], accepted_by: 'owner', acceptance_reference: 'decision'} | to json --raw | into binary)
    $raw | save --raw $receipt_path
    let output = ($f.root | path join 'new-output')
    let checked = (verify-input $receipt_path $f.registry $output $revision '1.2.3')
    assert equal $checked.receipt.bytes $raw
    assert equal (recheck-input $checked).receipt.bytes $raw
    let hostile = ({source_revision: $revision, version: '1.2.3', accepted_commits: [$commit], accepted_by: 'attacker', acceptance_reference: 'decision'} | to json --raw | into binary)
    $hostile | save --force --raw $receipt_path
    assert (rejected { recheck-input $checked })
    assert equal $checked.receipt.bytes $raw
    $raw | save --force --raw $receipt_path
    assert equal (recheck-input $checked).receipt.bytes $raw
    assert (not ($output | path exists -n))
}

def 'test registry verify: rejects approval mismatches and invalid fields' [] {
    let f = (fixture)
    let receipt_path = ($f.root | path join 'approval.json')
    let revision = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'
    let commit = 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb'
    let valid = {source_revision: $revision, version: '1.2.3', accepted_commits: [$commit], accepted_by: 'owner', acceptance_reference: 'decision'}
    let cases = [
        ($valid | update source_revision 'cccccccccccccccccccccccccccccccccccccccc')
        ($valid | update version '9.9.9')
        ($valid | update accepted_commits [])
        ($valid | update accepted_commits [$commit $commit])
        ($valid | update accepted_commits ['not-a-sha'])
        ($valid | update accepted_by '  ')
        ($valid | update acceptance_reference '')
        ($valid | reject version)
    ]
    for value in $cases {
        $value | to json --raw | into binary | save --force --raw $receipt_path
        assert (rejected { verify-input $receipt_path $f.registry ($f.root | path join 'output') $revision '1.2.3' })
    }
}

def 'test registry verify: invalid utf8 file is rejected without creating output' [] {
    let f = (fixture)
    let receipt_path = ($f.root | path join 'approval.json')
    0x[7b 22 6b 22 3a 22 ff 22 7d] | save --raw $receipt_path
    let output = ($f.root | path join 'new')
    assert (rejected { verify-input $receipt_path $f.registry $output 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa' '1.2.3' })
    assert (not ($output | path exists -n))
}

def 'test registry verify: changed output or duplicate receipt fails closed' [] {
    let f = (fixture)
    let receipt_path = ($f.root | path join 'approval.json')
    let revision = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'
    let commit = 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb'
    let raw = ({source_revision: $revision, version: '1.2.3', accepted_commits: [$commit], accepted_by: 'owner', acceptance_reference: 'decision'} | to json --raw | into binary)
    $raw | save --raw $receipt_path
    let output = ($f.root | path join 'fresh')
    let checked = (verify-input $receipt_path $f.registry $output $revision '1.2.3')
    mkdir $output
    assert (rejected { recheck-input $checked })
    let duplicate = ($'{"source_revision":"($revision)","source_revision":"($revision)"}' | into binary)
    $duplicate | save --force --raw $receipt_path
    assert (rejected { verify-input $receipt_path $f.registry ($f.root | path join 'other') $revision '1.2.3' })
}

def 'test registry verify: standalone nu preflight does not create output' [] {
    let f = (fixture)
    let receipt_path = ($f.root | path join 'approval.json')
    let revision = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'
    let commit = 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb'
    {source_revision: $revision, version: '1.2.3', accepted_commits: [$commit], accepted_by: 'owner', acceptance_reference: 'decision'} | to json --raw | save --raw $receipt_path
    let output = ($f.root | path join 'output')
    let script = ($env.CURRENT_FILE | path dirname | path join '../registry/receipt.nu' | path expand --strict)
    let result = (do { ^nu $script --receipt $receipt_path --registry $f.registry --output $output --revision $revision --version '1.2.3' } | complete)
    assert equal $result.exit_code 0
    assert ($result.stdout | str contains 'preflight only')
    let bad = (do { ^nu $script --receipt $receipt_path --registry $f.registry --output $output --revision $revision --version '9.9.9' } | complete)
    assert ($bad.exit_code != 0)
    assert (not ($output | path exists -n))
}

def main [] { run-tests }

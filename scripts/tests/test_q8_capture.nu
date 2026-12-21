#!/usr/bin/env nu
# Synthetic controls only: no Cargo, renderer, GPU, container or disk-floor teardown.
use std/assert
use ../ci/q8_capture.nu [snapshot select-artifact validate-tree enough execute supervise]

def rejects [f: closure] { assert (try { do $f; false } catch { true }) }

def main [] {
    let root = (($env.TMPDIR? | default '/tmp') | path join $"q8-nu-test-(random uuid)")
    mkdir --fail-if-exists $root
    let src = ($root | path join source)
    mkdir $src
    'one' | save --raw ($src | path join .hidden)
    let a = (snapshot $src ($root | path join first.json))
    'two' | save --raw --force ($src | path join .hidden)
    let b = (snapshot $src ($root | path join second.json))
    assert ($a != $b)
    let records = (open ($root | path join second.json))
    assert equal ($records | first | get path) '.hidden'
    ^chmod 755 ($src | path join .hidden)
    let c = (snapshot $src ($root | path join third.json))
    assert ($c != $b)
    ^ln -s .hidden ($src | path join link)
    let d = (snapshot $src ($root | path join fourth.json))
    assert ($c != $d)
    assert equal ((open ($root | path join fourth.json)) | where kind == symlink | get target | first) '.hidden'
    let exe = ($root | path join executable)
    'fake executable' | save --raw $exe
    let artifact = {reason: compiler-artifact, target: {name: shadow_uniform_snapshot, kind: [test]}, executable: $exe}
    let line = ($artifact | to json --raw)
    assert equal (select-artifact $line) $exe
    rejects { select-artifact $"($line)\n($line)" | ignore }
    rejects { select-artifact (($artifact | upsert target.kind [bin]) | to json --raw) | ignore }
    rejects { select-artifact (($artifact | upsert executable ($root | path join missing)) | to json --raw) | ignore }
    assert (validate-tree "100644 blob 0123456789012345678901234567890123456789\tsrc/file.rs")
    rejects { validate-tree "120000 blob 0123456789012345678901234567890123456789\tbad" | ignore }
    rejects { validate-tree "160000 commit 0123456789012345678901234567890123456789\tbad" | ignore }
    rejects { validate-tree "100644 blob 0123456789012345678901234567890123456789\t../bad" | ignore }
    assert (enough 16 16)
    assert (not (enough 15 16))
    let ok = (execute ['/usr/bin/printf' '%s' 'ok'] $root {PATH: '/usr/bin:/bin'})
    assert equal $ok.exit_code 0
    assert equal $ok.stdout 'ok'
    let bad = (execute ['/usr/bin/false'] $root {PATH: '/usr/bin:/bin'})
    assert ($bad.exit_code != 0)
    let clean = (execute ['/usr/bin/env'] $root {PATH: '/usr/bin:/bin', Q8_FAKE: 'yes'})
    assert ($clean.stdout | str contains 'Q8_FAKE=yes')
    assert (not ($clean.stdout | str contains 'Q8_MUST_NOT_LEAK='))
    let completed = (supervise { execute ['/usr/bin/printf' '%s' 'guarded'] $root {PATH: '/usr/bin:/bin'} } { 100 } 16 ($root | path join guard-ok.log) 10ms)
    assert equal $completed.exit_code 0
    assert equal $completed.stdout 'guarded'
    for i in 0..9 {
        let fast = (supervise { 42 } { 100 } 16 ($root | path join $"guard-fast-($i).log") 1ms)
        assert equal $fast 42
    }
    let failed = (supervise { execute ['/usr/bin/false'] $root {PATH: '/usr/bin:/bin'} } { 100 } 16 ($root | path join guard-fail.log) 10ms)
    assert ($failed.exit_code != 0)
    rejects { supervise { sleep 10sec; 'unexpected' } { 15 } 16 ($root | path join guard-low.log) 10ms | ignore }
    rejects { supervise { sleep 10sec; 'unexpected' } { error make {msg: 'fake df failure'} } 16 ($root | path join guard-df.log) 10ms | ignore }
    rm -r $root
    print 'Q8 Nushell runner: synthetic checks passed (no builds or renderer)'
}

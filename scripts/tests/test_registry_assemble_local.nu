#!/usr/bin/env nu
# Synthetic archive and Git fixtures only; not publication or release evidence.
use std/assert
use runner.nu *
use ../project.nu [PUBLISH]
use ../registry/index_identity.nu [index-path]
use ../registry/candidate_index_rows.nu [stage-rows]
use ../registry/stage_third_party.nu [stage-third-party]
use ../registry/assemble_local.nu [assemble]
use ../registry/assemble_rehearse.nu [destinations assemble-and-rehearse]
use ../registry/archive_contents.nu [recheck-archive-contents]
use test_registry_archive.nu

def rejected [body: closure] { try { do $body | ignore; false } catch { true } }

def fixture [] {
    let scratch = $'/tmp/sumie/registry-assembly-source-(random uuid)'
    mkdir ($scratch | path join outside-1.0.0)
    '[package]
name = "outside"
version = "1.0.0"
' | save --raw ($scratch | path join outside-1.0.0 Cargo.toml)
    let packed = (do { ^tar -C $scratch -czf ($scratch | path join outside-1.0.0.crate) outside-1.0.0 } | complete)
    if $packed.exit_code != 0 { error make {msg: 'synthetic tar failed'} }
    let bytes = (open --raw ($scratch | path join outside-1.0.0.crate) | into binary)
    rm -r $scratch
    let checksum = ($bytes | hash sha256)
    let lock = $'version = 4
[[package]]
name = "fixture-source"
version = "0.5.0"
[[package]]
name = "outside"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "($checksum)"
'
    let f = (test_registry_archive fixture $lock --version '0.5.0')
    let rows = ($f.root | path join rows)
    stage-rows $f.registry $rows $PUBLISH $f.version | ignore
    let index = ($f.root | path join outside-index)
    let archives = ($f.root | path join outside-archives)
    mkdir $index $archives
    $bytes | save --raw ($archives | path join outside-1.0.0.crate)
    let index_file = ($index | path join (index-path outside))
    mkdir ($index_file | path dirname)
    let row = {name: outside, vers: '1.0.0', cksum: $checksum, deps: [], features: {interesting: []}, yanked: false}
    (($row | to json --raw) + (char nl)) | save --raw $index_file
    let third = ($f.root | path join stage)
    stage-third-party ($f.repo | path join Cargo.lock) $index $archives $third | ignore
    $f | merge {rows: $rows, third: $third, out: ($f.root | path join assembled)}
}

def assemble-fixture [f: record] {
    assemble $f.receipt $f.repo $f.revision $f.version $f.manifest $f.registry $f.rows $f.third $f.output $f.out
}

def 'test assembly: source bound exact rows and changed output rejected' [] {
    let f = (fixture)
    let result = (try {
        let checked = (assemble-fixture $f)
        assert equal $checked.outcome 'content-consistency-only'
        assert equal ($checked.contents | length) (($PUBLISH | length) + 1)
        assert (not ($f.output | path exists -n))
        let relative = (index-path outside)
        assert equal (open --raw ($f.third | path join index $relative)) (open --raw ($f.out | path join registry index $relative))
        assert (rejected { assemble-fixture $f })
        'tamper' | save --append --raw ($f.out | path join third-party outside-1.0.0.crate)
        assert (rejected { recheck-archive-contents $checked })
        null
    } catch {|err| $err })
    rm -r $f.root
    if $result != null { error make $result }
}

def 'test assembly: missing conflicting or changed input cannot succeed' [] {
    let f = (fixture)
    let result = (try {

        assert (rejected { assemble $f.receipt $f.repo $f.revision $f.version $f.manifest $f.registry $f.rows $f.third $f.out $f.out }) 'sentinel overlap'
        if $nu.os-info.name == 'macos' {
            let alias = ($f.out | str replace '/tmp/' '/private/tmp/')
            assert (rejected { assemble $f.receipt $f.repo $f.revision $f.version $f.manifest $f.registry $f.rows $f.third $alias $f.out }) 'sentinel symlink alias'
        }

        assert (rejected { assemble $f.receipt $f.repo $f.revision $f.version $f.manifest $f.registry $f.rows $f.third $f.output ($f.repo | path join assembled) }) 'source overlap'
        'untracked' | save --raw ($f.repo | path join dirty)

        assert (rejected { assemble-fixture $f }) 'dirty source'
        rm ($f.repo | path join dirty)
        let row = ($f.rows | path join (index-path tsubo))
        let original = (open --raw $row | into binary)
        rm $row

        assert (rejected { assemble-fixture $f })

        assert (not ($f.out | path exists -n))
        $original | save --raw $row
        let conflict = ($f.third | path join index (index-path tsubo))
        mkdir ($conflict | path dirname)
        $original | save --raw $conflict

        assert (rejected { assemble-fixture $f })

        assert (not ($f.out | path exists -n))
        rm $conflict
        '{"bad":true}' | save --force --raw $row

        assert (rejected { assemble-fixture $f })

        assert (not ($f.out | path exists -n))
        $original | save --force --raw $row
        'changed' | save --append --raw ($f.third | path join third-party outside-1.0.0.crate)

        assert (rejected { assemble-fixture $f })

        assert ($f.out | path exists -n)

        assert (not ($f.output | path exists -n))
        null
    } catch {|err| $err })
    rm -r $f.root
    if $result != null { error make $result }
}

# The orchestration must preserve the live verification record and leave the
# attribution sentinel absent. This deliberately fails at the tool gate after
# a real synthetic assembly; it is not a successful Cargo rehearsal.
def 'test orchestration: paths are distinct before writes and verifier record reaches rehearsal' [] {
    let f = (fixture)
    let result = (try {
        let parent = (do { cd $f.root; ^pwd -P } | str trim)
        let sentinel = ($parent | path join attribution-sentinel)
        let assembly = ($parent | path join assembly)
        let rehearsal = ($parent | path join rehearsal)
        # /usr/bin/false can be a symlink on hosted runners, which the
        # production tool verifier correctly rejects before the version gate.
        # Use a caller-owned regular executable with an explicitly wrong version.
        let wrong_cargo = ($parent | path join wrong-cargo)
        "#!/bin/sh\nprintf '%s\\n' 'cargo 0.0.0 (synthetic)'\n" | save --raw $wrong_cargo
        let mode = (do { ^chmod 700 $wrong_cargo } | complete)
        assert equal $mode.exit_code 0
        assert equal (ls -l -D $wrong_cargo | first | get type) 'file'
        let version = (do { ^$wrong_cargo --version } | complete)
        assert equal $version.exit_code 0
        assert equal ($version.stdout | str trim) 'cargo 0.0.0 (synthetic)'
        let roots = [$f.repo $f.registry $f.rows $f.third]
        let paths = (destinations $roots $sentinel $assembly $rehearsal)
        assert equal $paths {sentinel: $sentinel, assembly: $assembly, rehearsal: $rehearsal}
        assert (rejected { destinations $roots $sentinel $assembly $sentinel }) 'rehearsal equals sentinel'
        assert (rejected { destinations $roots $assembly $assembly $rehearsal }) 'assembly equals sentinel'
        assert (rejected { destinations $roots $sentinel $assembly $assembly }) 'assembly equals rehearsal'
        assert (rejected { destinations $roots $sentinel $assembly ($parent | path join Assembly) }) 'case alias rejected conservatively'
        assert (rejected { destinations $roots $sentinel $assembly ($f.repo | path join rehearsal) }) 'rehearsal inside source'
        if $nu.os-info.name == 'macos' {
            let alias = ($sentinel | str replace '/private/tmp/' '/tmp/')
            assert (rejected { destinations $roots $sentinel $assembly $alias }) 'symlinked parent alias'
        }
        assert (not ($assembly | path exists -n))
        assert (rejected { assemble-and-rehearse $f.receipt $f.repo ('0' | fill -c '0' -w 40) $f.manifest $f.registry $f.rows $f.third $sentinel $assembly $rehearsal /usr/bin/false /usr/bin/false }) 'approval is not manufactured'
        assert (not ($assembly | path exists -n))
        'occupied' | save --raw $sentinel
        assert (rejected { destinations $roots $sentinel $assembly $rehearsal }) 'occupied sentinel'
        rm $sentinel
        assert (not ($assembly | path exists -n))
        let failure = (try {
            assemble-and-rehearse $f.receipt $f.repo $f.revision $f.manifest $f.registry $f.rows $f.third $sentinel $assembly $rehearsal $wrong_cargo $wrong_cargo | ignore
            null
        } catch {|err| $err.msg })
        # Report the actual caught error on CI: an earlier filesystem, input,
        # or tool-type rejection is not equivalent to reaching the Cargo gate.
        assert equal $failure 'cargo is not version 1.90.0'
        assert ($assembly | path exists -n)
        assert (not ($rehearsal | path exists -n))
        assert (not ($sentinel | path exists -n))

        # A symlink to the same executable must still be rejected by the
        # production regular-file policy, not accepted as a tool.
        let linked_cargo = ($parent | path join linked-cargo)
        let link = (do { ^ln -s $wrong_cargo $linked_cargo } | complete)
        assert equal $link.exit_code 0
        let assembly_for_link = ($parent | path join assembly-for-link)
        let link_failure = (try {
            assemble-and-rehearse $f.receipt $f.repo $f.revision $f.manifest $f.registry $f.rows $f.third $sentinel $assembly_for_link $rehearsal $linked_cargo $wrong_cargo | ignore
            null
        } catch {|err| $err.msg })
        assert equal $link_failure 'cargo must be a regular file'
        assert ($assembly_for_link | path exists -n)
        assert (not ($rehearsal | path exists -n))
        assert (not ($sentinel | path exists -n))
        null
    } catch {|err| $err })
    rm -r $f.root
    if $result != null { error make $result }
}

def main [] { run-tests }

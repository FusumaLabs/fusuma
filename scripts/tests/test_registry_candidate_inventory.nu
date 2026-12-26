#!/usr/bin/env nu
# Synthetic Git and archives only; no real release artifacts or approval.
use std/assert
use runner.nu *
use ../project.nu [PUBLISH]
use ../registry/candidate_index_rows.nu [stage-rows]
use ../registry/candidate_inventory.nu [create-inventory]
use ../registry/index_identity.nu [index-path]
use ../registry/archive_identity.nu [verify-archives]
use ../registry/git_attribution.nu [verify-attribution]
use test_registry_archive.nu

def rejected [body: closure] { try { do $body | ignore; false } catch { true } }
def fixture [] {
    let f = (test_registry_archive fixture --version '0.5.0')
    let rows = ($f.root | path join rows)
    stage-rows $f.registry $rows $PUBLISH $f.version | ignore
    $f | merge {rows: $rows, dest: ($f.root | path join inventory)}
}
def create [f: record] {
    create-inventory $f.receipt $f.repo $f.revision $f.version $f.registry $f.rows $f.output $f.dest
}

def 'test inventory: deterministic exact output passes existing verifier' [] {
    let f = (fixture)
    let result = (try {
        let written = (create $f)
        assert equal $written.outcome 'local-inventory-only'
        let value = (open $written.manifest)
        assert equal $value.source_revision $f.revision
        assert equal $value.version $f.version
        assert equal ($value.packages | columns | sort) ($PUBLISH | sort)
        let att = (verify-attribution $f.receipt $f.registry $f.output $f.repo $f.revision $f.version)
        verify-archives $att $written.manifest | ignore
        let again = (create ($f | update dest ($f.root | path join inventory2)))
        assert equal (open --raw $written.manifest) (open --raw $again.manifest)
        assert equal $written.sha256 $again.sha256
        assert (rejected { create $f })
        assert (not ($f.output | path exists -n))
        null
    } catch {|err| $err })
    rm -r $f.root
    if $result != null { error make $result }
}

def 'test inventory: dirty source corrupt row archive and missing set rejected' [] {
    let f = (fixture)
    let result = (try {
        'dirty' | save --raw ($f.repo | path join dirty)
        assert (rejected { create $f })
        rm ($f.repo | path join dirty)
        assert (rejected { create ($f | update revision ('a' | fill -w 40 -c 'a')) })
        assert (rejected { create ($f | update receipt ($f.root | path join missing-approval.json)) })
        assert (rejected { create ($f | update dest ($f.repo | path join inventory)) })
        assert (rejected { create ($f | update output $f.dest) })
        let extra_archive = ($f.registry | path join 'extra-0.5.0.crate')
        'extra' | save --raw $extra_archive
        assert (rejected { create $f })
        # The archive validator runs after creating a private pending destination.
        assert (not (($f.dest | path join manifest.json) | path exists -n))
        rm -r $f.dest
        rm $extra_archive
        let path = ($f.rows | path join (index-path tsubo))
        let original = (open --raw $path | into binary)
        '{"bad":true}' | save --force --raw $path
        assert (rejected { create $f })
        $original | save --force --raw $path
        rm $path
        assert (rejected { create $f })
        $original | save --raw $path
        let extra = ($f.rows | path join extra)
        '{}' | save --raw $extra
        assert (rejected { create $f })
        rm $extra
        let archive = ($f.registry | path join 'tsubo-0.5.0.crate')
        'bad' | save --append --raw $archive
        assert (rejected { create $f })
        assert (not ($f.dest | path exists -n))
        null
    } catch {|err| $err })
    rm -r $f.root
    if $result != null { error make $result }
}

def 'test inventory: archive vcs mismatch is not healed by regenerated row' [] {
    let f = (fixture)
    let result = (try {
        let dir = ($f.build | path join 'tsubo-0.5.0')
        {git: {sha1: ('0' | fill -w 40 -c '0')}, path_in_vcs: 'crates/tsubo'} | to json --raw | save --force --raw ($dir | path join '.cargo_vcs_info.json')
        let archive = ($f.registry | path join 'tsubo-0.5.0.crate')
        let packed = (do { ^tar -C $f.build -czf $archive 'tsubo-0.5.0' } | complete)
        assert equal $packed.exit_code 0
        rm -r $f.rows
        stage-rows $f.registry $f.rows $PUBLISH $f.version | ignore
        assert (rejected { create $f })
        assert (not (($f.dest | path join manifest.json) | path exists -n))
        null
    } catch {|err| $err })
    rm -r $f.root
    if $result != null { error make $result }
}

def main [] { run-tests }

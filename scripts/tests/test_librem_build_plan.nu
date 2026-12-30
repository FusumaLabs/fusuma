#!/usr/bin/env nu
# Synthetic local Git and archive bytes: no package build, install or device run.
use std/assert
use ../linux-mobile/librem_build_plan.nu [plan]

def rejects [f: closure] { assert (try { do $f | ignore; false } catch { true }) }

def main [] {
    let scratch = (mktemp -d)
    let root = ($scratch | path join source)
    mkdir $root
    ^git init -q $root
    'committed lock bytes' | save ($root | path join Cargo.lock)
    ^git -C $root add Cargo.lock
    with-env {GIT_AUTHOR_NAME: 'Test' GIT_AUTHOR_EMAIL: 'test@example.invalid' GIT_COMMITTER_NAME: 'Test' GIT_COMMITTER_EMAIL: 'test@example.invalid' GIT_AUTHOR_DATE: '@1700000000 +0000' GIT_COMMITTER_DATE: '@1700000000 +0000'} {
        ^git -C $root -c commit.gpgsign=false commit -q -m fixture
    }
    let sha = (^git -C $root rev-parse HEAD | str trim)
    let lock = ($scratch | path join lock)
    let archive = ($scratch | path join archive)
    cp ($root | path join Cargo.lock) $lock
    'vendored source bytes' | save $archive
    let approved = (open --raw $archive | hash sha256)
    let receipt = (plan $root $sha 1700000000 $lock $archive $approved)
    assert equal $receipt.target_intent 'pureos-librem5-phosh-aarch64'
    assert equal $receipt.environment {SOURCE_DATE_EPOCH: '1700000000', TZ: 'UTC'}
    assert equal $receipt.package_command ['dpkg-buildpackage' '-us' '-uc' '-b']
    assert equal $receipt.verification 'local-git-and-operator-approved-digest-only'
    let cli = (do { ^nu --no-config-file scripts/linux-mobile/librem_build_plan.nu --root $root --commit $sha --epoch 1700000000 --lock $lock --archive $archive --approved-archive-sha256 $approved } | complete)
    assert equal $cli.exit_code 0
    assert equal ($cli.stdout | from json) $receipt
    let other_lock = ($scratch | path join second-lock)
    let other_archive = ($scratch | path join second-archive)
    cp $lock $other_lock
    cp $archive $other_archive
    assert equal (plan $root $sha 1700000000 $other_lock $other_archive $approved) $receipt
    let missing_cli = (do { ^nu --no-config-file scripts/linux-mobile/librem_build_plan.nu --root $root --commit $sha } | complete)
    assert ($missing_cli.exit_code != 0)
    let blob = (^git -C $root rev-parse $'($sha):Cargo.lock' | str trim)
    let blob_error = (try { plan $root $blob 1700000000 $lock $archive $approved | ignore; '' } catch {|e| $e.msg })
    assert equal $blob_error 'source identity must name a commit'
    rejects { plan $root $sha 1700000001 $lock $archive $approved }
    rejects { plan $root ($sha | str substring 0..7) 1700000000 $lock $archive $approved }
    rejects { plan $root ('0' | fill -a right -c '0' -w 40) 1700000000 $lock $archive $approved }
    rejects { plan $root $sha 1700000000 $lock $archive ('f' | fill -a right -c 'f' -w 64) }
    rejects { plan $root $sha 1700000000 $lock $archive 'bad' }
    rejects { plan $root $sha 1700000000 ($scratch | path join missing) $archive $approved }
    rejects { plan ($scratch | path join missing) $sha 1700000000 $lock $archive $approved }
    'changed' | save --force $lock
    rejects { plan $root $sha 1700000000 $lock $archive $approved }
    cp --force ($root | path join Cargo.lock) $lock
    'changed archive' | save --force $archive
    rejects { plan $root $sha 1700000000 $lock $archive $approved }
    cp --force $other_archive $archive
    ^ln -s $lock ($scratch | path join link)
    rejects { plan $root $sha 1700000000 ($scratch | path join link) $archive $approved }
    rejects { plan $root $sha 1700000000 $lock $lock (open --raw $lock | hash sha256) }
    rm -r $scratch
    print 'Librem build plan: synthetic Git, pinned lock, epoch and archive controls passed; no build or device run'
}

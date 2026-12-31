#!/usr/bin/env nu
# Fake tools and files only: this test does not build a Debian package.
use std/assert
use ../linux-mobile/librem_build_run.nu [build]

def rejects [f: closure] { assert (try { do $f | ignore; false } catch { true }) }
def digest [file: string] { open --raw $file | hash sha256 }

def main [] {
    let scratch = (mktemp -d | path expand)
    let root = ($scratch | path join build source)
    mkdir $root
    ^git init -q $root
    'committed lock bytes' | save ($root | path join Cargo.lock)
    'real source' | save ($root | path join tracked)
    ^git -C $root add Cargo.lock tracked
    with-env {GIT_AUTHOR_NAME: 'Test' GIT_AUTHOR_EMAIL: 'test@example.invalid' GIT_COMMITTER_NAME: 'Test' GIT_COMMITTER_EMAIL: 'test@example.invalid' GIT_AUTHOR_DATE: '@1700000000 +0000' GIT_COMMITTER_DATE: '@1700000000 +0000'} {
        ^git -C $root -c commit.gpgsign=false commit -q -m fixture
    }
    let sha = (^git -C $root rev-parse HEAD | str trim)
    mkdir ($root | path join vendor) ($root | path join debian) ($root | path join .cargo)
    'operator supplied config' | save ($root | path join .cargo config.toml)
    let lock = ($scratch | path join lock)
    cp ($root | path join Cargo.lock) $lock
    let archive = ($scratch | path join archive)
    'vendor archive' | save $archive
    let bin = ($scratch | path join bin); mkdir $bin
    let cargo = ($bin | path join cargo); let rustc = ($bin | path join rustc); let dpkg = ($bin | path join dpkg-buildpackage)
    '#!/bin/sh\necho cargo-fixture\n' | str replace -a '\n' (char nl) | save $cargo
    '#!/bin/sh
printf "rustc fixture\\nhost: aarch64-unknown-linux-gnu\\n"
' | save $rustc
    let marker = ($scratch | path join invoked)
    $'#!/bin/sh
if [ "$1" = "--version" ]; then echo fixture-dpkg; exit 0; fi
[ "$*" = "-us -uc -b" ] || exit 3
[ "$SOURCE_DATE_EPOCH" = "1700000000" ] || exit 4
[ "$TZ" = "UTC" ] || exit 5
[ "$CARGO_NET_OFFLINE" = "true" ] || exit 6
[ "$CARGO_BUILD_JOBS" = "2" ] || exit 7
[ "$RUSTC" = "($rustc)" ] || exit 8
[ "`command -v cargo`" = "($cargo)" ] || exit 9
printf invoked > "($marker)"
printf synthetic > ../fusuma-showcase-mobile_0.4.0-1_arm64.deb
' | save $dpkg
    ^chmod 755 $cargo $rustc $dpkg
    let hashes = {cargo: (digest $cargo) rustc: (digest $rustc) dpkg: (digest $dpkg)}
    let approved = (digest $archive)
    let missing_cli = (do { ^nu --no-config-file scripts/linux-mobile/librem_build_run.nu --source $root } | complete)
    assert ($missing_cli.exit_code != 0)
    let rustc_script = (open --raw $rustc)
    ($rustc_script | str replace 'aarch64-unknown-linux-gnu' 'x86_64-unknown-linux-gnu') | save --force $rustc
    ^chmod 755 $rustc
    rejects { build $root $sha 1700000000 $lock $archive $approved $cargo $rustc $dpkg ($hashes | update rustc (digest $rustc)) }
    $rustc_script | save --force $rustc
    ^chmod 755 $rustc
    rejects { build $root $sha 1700000000 $lock $archive ('f' | fill -a right -c 'f' -w 64) $cargo $rustc $dpkg $hashes }
    rejects { build $root $sha 1700000000 $lock $archive $approved $cargo $rustc $dpkg ($hashes | update rustc ('0' | fill -a right -c '0' -w 64)) }
    assert (not ($marker | path exists))
    'changed' | save --force ($root | path join tracked)
    rejects { build $root $sha 1700000000 $lock $archive $approved $cargo $rustc $dpkg $hashes }
    assert (not ($marker | path exists))
    'real source' | save --force ($root | path join tracked)
    'extra' | save ($scratch | path join build stale)
    rejects { build $root $sha 1700000000 $lock $archive $approved $cargo $rustc $dpkg $hashes }
    rm ($scratch | path join build stale)
    mkdir ($root | path join target)
    rejects { build $root $sha 1700000000 $lock $archive $approved $cargo $rustc $dpkg $hashes }
    rm -r ($root | path join target)
    mkdir ($root | path join .cargo-home)
    rejects { build $root $sha 1700000000 $lock $archive $approved $cargo $rustc $dpkg $hashes }
    rm -r ($root | path join .cargo-home)
    assert (not ($marker | path exists))
    let receipt = (build $root $sha 1700000000 $lock $archive $approved $cargo $rustc $dpkg $hashes)
    assert ($marker | path exists)
    assert equal $receipt.source_commit $sha
    assert equal $receipt.package.sha256 ('synthetic' | hash sha256)
    assert equal $receipt.command ['dpkg-buildpackage' '-us' '-uc' '-b']
    assert equal $receipt.output_directory ($scratch | path join build)
    assert equal $receipt.verification 'operator-controlled-single-invocation-not-independent-build-attestation'
    rejects { build $root $sha 1700000000 $lock $archive $approved $cargo $rustc $dpkg $hashes }
    # Separate worktrees and output directories are observable, not proof of independent builders.
    let second = ($scratch | path join build-two source)
    mkdir ($scratch | path join build-two)
    let worktree = (do { ^git -C $root worktree add --detach $second $sha } | complete)
    assert equal $worktree.exit_code 0
    mkdir ($second | path join vendor) ($second | path join debian) ($second | path join .cargo)
    'operator supplied config' | save ($second | path join .cargo config.toml)
    let second_receipt = (build $second $sha 1700000000 $lock $archive $approved $cargo $rustc $dpkg $hashes)
    assert equal $second_receipt.package $receipt.package
    assert ($second_receipt.output_directory != $receipt.output_directory)
    assert equal $second_receipt.tools $receipt.tools
    let third = ($scratch | path join build-three source)
    mkdir ($scratch | path join build-three)
    let worktree = (do { ^git -C $root worktree add --detach $third $sha } | complete)
    assert equal $worktree.exit_code 0
    mkdir ($third | path join vendor) ($third | path join debian) ($third | path join .cargo)
    'operator supplied config' | save ($third | path join .cargo config.toml)
    let cli = (do { ^nu --no-config-file scripts/linux-mobile/librem_build_run.nu --source $third --commit $sha --epoch 1700000000 --lock $lock --archive $archive --archive-sha $approved --cargo $cargo --rustc $rustc --dpkg $dpkg --cargo-sha $hashes.cargo --rustc-sha $hashes.rustc --dpkg-sha $hashes.dpkg } | complete)
    assert equal $cli.exit_code 0
    let cli_receipt = ($cli.stdout | from json)
    assert equal $cli_receipt.package $receipt.package
    assert equal $cli_receipt.output_directory ($scratch | path join build-three)
    rm ($scratch | path join build fusuma-showcase-mobile_0.4.0-1_arm64.deb)
    # Even successful packaging cannot silently change the fingerprinted Cargo config.
    '#!/bin/sh\nif [ "$1" = "--version" ]; then echo fixture; exit 0; fi\nprintf changed > .cargo/config.toml\nprintf synthetic > ../fusuma-showcase-mobile_0.4.0-1_arm64.deb\n' | str replace -a '\n' (char nl) | save --force $dpkg
    ^chmod 755 $dpkg
    let changed_config_hashes = ($hashes | update dpkg (digest $dpkg))
    rejects { build $root $sha 1700000000 $lock $archive $approved $cargo $rustc $dpkg $changed_config_hashes }
    rm ($scratch | path join build fusuma-showcase-mobile_0.4.0-1_arm64.deb)
    'operator supplied config' | save --force ($root | path join .cargo config.toml)
    # A successful command with no output is not a successful build.
    '#!/bin/sh\nexit 0\n' | str replace -a '\n' (char nl) | save --force $dpkg
    ^chmod 755 $dpkg
    let no_output_hashes = ($hashes | update dpkg (digest $dpkg))
    rejects { build $root $sha 1700000000 $lock $archive $approved $cargo $rustc $dpkg $no_output_hashes }
    # One nonempty, wrong-named package must not satisfy the output contract.
    '#!/bin/sh\nif [ "$1" = "--version" ]; then echo fixture; exit 0; fi\nprintf wrong > ../wrong.deb\n' | str replace -a '\n' (char nl) | save --force $dpkg
    ^chmod 755 $dpkg
    let wrong_name_hashes = ($hashes | update dpkg (digest $dpkg))
    rejects { build $root $sha 1700000000 $lock $archive $approved $cargo $rustc $dpkg $wrong_name_hashes }
    rm ($scratch | path join build wrong.deb)
    # An explicit failure is not accepted either.
    '#!/bin/sh\nif [ "$1" = "--version" ]; then echo fixture; exit 0; fi\nexit 1\n' | str replace -a '\n' (char nl) | save --force $dpkg
    ^chmod 755 $dpkg
    let failing_hashes = ($hashes | update dpkg (digest $dpkg))
    rejects { build $root $sha 1700000000 $lock $archive $approved $cargo $rustc $dpkg $failing_hashes }
    rm -r $scratch
    print 'Librem controlled build: synthetic command and rejection controls passed; no real package build'
}

#!/usr/bin/env nu
# Adapted from the stem-mqtt Darling lane. Deliberately no native UI/GPU tests.
export def test_executables [lines: list<string>] {
    $lines | each {|line| try { $line | from json } catch { null } }
        | compact
        | where {|record|
            ($record.reason? == 'compiler-artifact' and $record.profile.test? == true and $record.executable? != null) and ('lib' in ($record.target.kind? | default []))
        }
        | get executable | uniq
}

def main [output: path] {
    mkdir $output
    let out = ($output | path expand)
    let target = 'x86_64-apple-darwin'
    # The manual trial retains every test, including the Sumie shadow regression.
    let packages = if ($env.FUSUMA_DARLING_SCOPE? | default 'tsubo') == 'expanded' {
        [tsubo sumie fusuma-ui fusuma]
    } else { [tsubo] }
    let builds = ($packages | each {|package|
        let features = match $package {
            # Darling cannot reliably unwind intentional panics. Native debug CI
            # still runs those assertions; use the headless release suite here.
            fusuma => ['--release']
            'fusuma-ui' => ['--no-default-features' '--features' 'box-model']
            _ => ['--no-default-features']
        }
        let build = (do { ^cargo zigbuild --target $target --locked -p $package ...$features --lib --tests --message-format=json } | complete)
        $build.stdout | save ($out | path join $'($package)-build.jsonl')
        $build.stderr | save ($out | path join $'($package)-build.stderr')
        let bins = (test_executables ($build.stdout | lines))
        if $build.exit_code != 0 or ($bins | length) != 1 {
            print --stderr $'Darling Mach-O unit-test build failed for ($package); see artifacts'
            {package: $package, executable: null}
        } else {
            {package: $package, executable: $bins.0}
        }
    })
    $builds | to json | save ($out | path join 'builds.json')
    let bins = ($builds | get executable | compact)
    if ($bins | is-empty) { error make {msg: 'No Mach-O test binaries built'} }
    $bins | str join "\n" | save ($out | path join 'executables.txt')
    let archive = ($out | path join 'darling.zip')
    try {
        ^curl --fail --location --silent --show-error --retry 3 --output $archive 'https://github.com/darlinghq/darling/releases/download/v0.1.20260608/debs_20260608.zip'
        let sha = (^sha256sum $archive | split row ' ' | first)
        if $sha != '27469ef3932da2e91dd7fb34b70e3628a3e54b7af9fb5480051f44af35eca1fd' { error make {msg: 'Darling archive checksum mismatch'} }
        let deb_dir = ($out | path join 'debs')
        ^unzip -q $archive -d $deb_dir
        let debs = (glob ($deb_dir | path join '**' '*.deb'))
        if ($debs | is-empty) { error make {msg: 'Darling package archive is empty'} }
        ^sudo apt-get update
        ^sudo apt-get install -y ...$debs
    } catch {|err|
        if ($archive | path exists) { rm $archive }
        if ($out | path join 'debs' | path exists) { rm -r ($out | path join 'debs') }
        error make {msg: $err.msg}
    }
    rm $archive
    rm -r ($out | path join 'debs')
    ^sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0
    # Redirect before Darling first starts, so its background server cannot hold a capture pipe open.
    let smoke_log = ($out | path join 'smoke.log')
    try {
        ^timeout --kill-after=10 120 darling shell uname -sm o+e> $smoke_log
        if (open --raw $smoke_log | str trim) !~ 'Darwin\s+x86_64' { error make {msg: 'Darling did not report an Intel Darwin guest'} }
        let results = ($bins | each {|exe|
            let name = ($exe | path basename)
            let log = ($out | path join $'($name).log')
            let result = (do { ^timeout --kill-after=10 120 darling $exe --test-threads=1 --nocapture } | complete)
            ($result.stdout + $result.stderr) | save $log
            {binary: $name, passed: ($result.exit_code == 0 and ($result.stdout =~ '[1-9][0-9]* passed; 0 failed'))}
        })
        $results | to json | save ($out | path join 'results.json')
        print $results
        if ($bins | length) != ($packages | length) or ($results | any {|r| not $r.passed}) {
            error make {msg: 'Darling build or unit-test failure; see artifacts'}
        }
    } catch {|err|
        do { ^timeout --kill-after=10 30 darling shutdown } | complete | ignore
        error make {msg: $err.msg}
    }
    do { ^timeout --kill-after=10 30 darling shutdown } | complete | ignore
}

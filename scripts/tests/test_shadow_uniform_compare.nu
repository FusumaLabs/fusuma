#!/usr/bin/env nu
use std/assert
use ../shadow_uniform_compare.nu [frames compare-frames provenance]

def rejects [f: closure] {
    assert (try { do $f; false } catch { true })
}

def capture [negative: bool] {
    let normal = (1..1600 | each { 'ebdccdff' } | str join '')
    let black = ('000000ff' + ($normal | str substring 8..))
    mut lines = []
    for format in ['rgba8' 'rgb565'] {
        for shape in 0..7 {
            for cast in 0..2 {
                for clip in ['Rect { x: 0, y: 0, w: 40, h: 40 }' 'Rect { x: 10, y: 5, w: 17, h: 25 }'] {
                    for kind in 0..2 {
                        let p = if $negative and ($lines | is-empty) { $black } else { $normal }
                        $lines = ($lines | append $"FRAME ($format) shape=($shape) cast=($cast) clip=($clip) kind=($kind) ($p)")
                    }
                }
            }
        }
    }
    (['test capture_uniform_shadows_for_exact_comparison ... '] | append $lines | append 'ok' | append 'test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.1s' | str join "\n")
}

def main [] {
    let normal = (capture false)
    let altered = (capture true)
    let b = (frames $normal)
    let n = (frames $altered)
    assert equal ($b | length) 288
    let result = (compare-frames $b $b $n)
    assert equal [$result.frames $result.frames_per_format $result.negative_changed_pixels] [288 144 1]
    rejects { compare-frames $b $b $b | ignore }
    let two = ($n | update 1 (($n | get 1) | str replace 'ebdccdff' '000000ff'))
    rejects { compare-frames $b $b $two | ignore }
    let two_same = ($n | update 0 (($n | get 0) | str replace 'ebdccdff' '000000ff'))
    rejects { compare-frames $b $b $two_same | ignore }
    rejects { compare-frames $b $n $n | ignore }
    rejects { frames ($normal | str replace 'shape=0 cast=0' 'shape=9 cast=0') | ignore }
    rejects { frames ($normal | str replace 'ebdccdff' 'ebdccd') | ignore }
    rejects { frames ($normal | str replace 'test result: ok.' 'test result: FAILED.') | ignore }
    rejects { frames ($normal | lines | skip 2 | str join "\n") | ignore }
    let bad = ($normal | lines | update 2 (($normal | lines | get 1)) | str join "\n")
    rejects { frames $bad | ignore }

    let dir = (($env.TMPDIR? | default "/tmp") | path join $"q8-comparator-(random uuid)")
    mkdir $dir
    let fixture = ($env.CURRENT_FILE | path dirname | path join ../../crates/sumie/tests/shadow_uniform_snapshot.rs | path expand)
    let bin = ($dir | path join 'fixture-bin')
    'synthetic executable, not a renderer' | save --raw $bin
    let p0 = ($dir | path join baseline.log)
    let p1 = ($dir | path join candidate.log)
    let p2 = ($dir | path join negative.log)
    $normal | save --raw $p0
    $normal | save --raw $p1
    $altered | save --raw $p2
    let record = {|path, negative|
        {source_commit: (1..40 | each { 'a' } | str join ''), source_tree_sha256: (1..64 | each { 'b' } | str join ''), fixture_path: $fixture, fixture_sha256: (open --raw $fixture | hash sha256), executable_path: $bin, executable_sha256: (open --raw $bin | hash sha256), capture_path: $path, capture_sha256: (open --raw $path | hash sha256), rustc_verbose: 'synthetic rustc', target: 'synthetic target', features: 'synthetic features', profile: 'synthetic profile', command: 'cargo test --test shadow_uniform_snapshot -- --ignored --nocapture', machine: 'synthetic machine', negative_control: $negative}
    }
    let manifest = {schema: 1, width: 40, height: 40, frames_per_format: 144, formats: ['rgba8' 'rgb565'], probe_encoding: 'rgba8', baseline: (do $record $p0 false), candidate: (do $record $p1 false), negative: (do $record $p2 true)}
    assert (provenance $manifest)
    rejects { provenance ($manifest | update width 39) | ignore }
    rejects { provenance ($manifest | update candidate.features 'other') | ignore }
    rejects { provenance ($manifest | update negative.source_commit (1..40 | each { 'c' } | str join '')) | ignore }
    rejects { provenance ($manifest | update negative.negative_control false) | ignore }
    rejects { provenance ($manifest | update candidate.capture_sha256 (1..64 | each { '0' } | str join '')) | ignore }
    rejects { provenance ($manifest | update baseline.fixture_sha256 (1..64 | each { '0' } | str join '')) | ignore }
    let manifest_file = ($dir | path join manifest.json)
    $manifest | to json | save --raw $manifest_file
    let script = ($env.CURRENT_FILE | path dirname | path join ../shadow_uniform_compare.nu | path expand)
    let cli = (do { nu --no-config-file $script $manifest_file } | complete)
    assert equal $cli.exit_code 0
    assert equal (($cli.stdout | from json).comparison.negative_changed_pixels) 1
    # An authentic hash for an unmodified negative capture is not a negative control.
    let no_change = ($manifest | update negative (do $record $p1 true))
    $no_change | to json | save --raw --force $manifest_file
    let no_change_cli = (do { nu --no-config-file $script $manifest_file } | complete)
    assert ($no_change_cli.exit_code != 0)
    $manifest | to json | save --raw --force $manifest_file
    'tampered capture' | save --raw --force $p1
    let bad_cli = (do { nu --no-config-file $script $manifest_file } | complete)
    assert ($bad_cli.exit_code != 0)
    rm -r $dir
    print 'Uniform shadow comparator: synthetic tests passed (no renderer capture)'
}

#!/usr/bin/env nu
# Compares retained captures only; does not build, run, or attest their origin.
const SCRIPT = (path self)
const FIXTURE_SHA256 = 'f21f4ace542506c4f779785214fa26d23cf40794e68eee5ede34f8e2b0c429c5'

def fail [s: string] { error make {msg: $"uniform-shadow: ($s)"} }

def hex [s: string, n: int, name: string] {
    if ($s | str length) != $n or $s !~ '^[0-9a-f]+$' { fail $"invalid ($name)" }
}

def digest-file [path: string, expected: string, name: string] {
    hex $expected 64 $"($name) sha256"
    let actual = (try { open --raw $path | hash sha256 } catch { fail $"cannot read ($name): ($path)" })
    if $actual != $expected { fail $"($name) sha256 mismatch: ($path)" }
}

# Validate the exact pinned fixture matrix, including ordering, labels, dimensions and every byte.
export def frames [log: string] {
    let named = ($log | lines | where {|line| $line == 'test capture_uniform_shadows_for_exact_comparison ... ' or $line == 'test capture_uniform_shadows_for_exact_comparison ...' })
    if ($named | length) != 1 { fail 'capture does not identify the expected fixture test' }
    let all_results = ($log | lines | where {|line| $line | str starts-with 'test result:' })
    let result = ($all_results | where {|line| $line =~ '^test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; .* filtered out;' })
    if ($all_results | length) != 1 or ($result | length) != 1 { fail 'capture does not contain one successful single-test result' }
    let lines = ($log | lines | where {|line| $line | str starts-with 'FRAME ' })
    if ($lines | length) != 288 { fail $"expected 288 frames, found ($lines | length)" }
    mut out = []
    mut i = 0
    for format in ['rgba8' 'rgb565'] {
        for shape in 0..7 {
            for cast in 0..2 {
                for clip in ['Rect { x: 0, y: 0, w: 40, h: 40 }' 'Rect { x: 10, y: 5, w: 17, h: 25 }'] {
                    for kind in 0..2 {
                        let prefix = $"FRAME ($format) shape=($shape) cast=($cast) clip=($clip) kind=($kind) "
                        let line = ($lines | get $i)
                        if not ($line | str starts-with $prefix) { fail $"frame ($i) has wrong or out-of-order identity" }
                        let pixels = ($line | str substring ($prefix | str length)..)
                        hex $pixels 12800 $"frame ($i) pixels \(40x40 RGBA8 probe bytes\)"
                        $out = ($out | append $pixels)
                        $i = $i + 1
                    }
                }
            }
        }
    }
    $out
}

# The actual fixture changes only pixel (0,0) in the first rgba8 frame, from its
# opaque background to black. Compare all remaining bytes, not just checksums.
export def compare-frames [baseline: list, candidate: list, negative: list] {
    if ($baseline | length) != 288 or ($candidate | length) != 288 or ($negative | length) != 288 { fail 'incomplete frame matrix' }
    for i in 0..287 {
        let b = ($baseline | get $i)
        let c = ($candidate | get $i)
        let n = ($negative | get $i)
        if $b != $c { fail $"baseline/candidate pixels differ in frame ($i)" }
        if $i == 0 {
            if ($c | str substring 0..7) != 'ebdccdff' { fail 'candidate control pixel is not the expected background' }
            if ($n | str substring 0..7) != '000000ff' { fail 'negative control pixel is not opaque black' }
            if ($c | str substring 8..) != ($n | str substring 8..) { fail 'negative control changed another pixel in frame 0' }
        } else if $c != $n { fail $"negative control changed another frame ($i)" }
    }
    {frames: 288, formats: ['rgba8' 'rgb565'], frames_per_format: 144, width: 40, height: 40, probe_encoding: 'rgba8', equal: true, negative_changed_pixels: 1, negative_location: {format: 'rgba8', shape: 0, cast: 0, clip: 0, kind: 0, x: 0, y: 0}}
}

# All provenance beyond the hashed files is operator-supplied; it is not a build attestation.
export def provenance [manifest: record] {
    if $manifest.schema != 1 { fail 'unsupported manifest schema' }
    if $manifest.width != 40 or $manifest.height != 40 or $manifest.frames_per_format != 144 or $manifest.formats != ['rgba8' 'rgb565'] or $manifest.probe_encoding != 'rgba8' { fail 'incorrect fixture dimensions, formats, frame count, or probe encoding' }
    let captures = [$manifest.baseline $manifest.candidate $manifest.negative]
    for index in 0..2 {
        let c = ($captures | get $index)
        hex $c.source_commit 40 'source commit'
        hex $c.source_tree_sha256 64 'source tree fingerprint'
        if $c.fixture_sha256 != $FIXTURE_SHA256 { fail 'fixture source differs from the pinned fixture' }
        digest-file $c.fixture_path $c.fixture_sha256 'fixture source'
        digest-file $c.executable_path $c.executable_sha256 'executable'
        digest-file $c.capture_path $c.capture_sha256 'capture'
        for field in ['rustc_verbose' 'target' 'features' 'profile' 'command' 'machine'] {
            let value = ($c | get $field)
            if ($value | describe) != 'string' or ($value | str trim | is-empty) { fail $"missing ($field)" }
        }
        if not ($c.command | str contains 'shadow_uniform_snapshot') or not ($c.command | str contains '--ignored') or not ($c.command | str contains '--nocapture') { fail 'command must identify the fixture and ignored nocapture run' }
        if $c.negative_control != ($index == 2) { fail 'incorrect negative-control declaration' }
    }
    for field in ['rustc_verbose' 'target' 'features' 'profile' 'command' 'machine' 'fixture_sha256'] {
        if (($manifest.baseline | get $field) != ($manifest.candidate | get $field)) or (($manifest.candidate | get $field) != ($manifest.negative | get $field)) { fail $"capture ($field) differs" }
    }
    for field in ['source_commit' 'source_tree_sha256' 'executable_sha256'] {
        if ($manifest.candidate | get $field) != ($manifest.negative | get $field) { fail $"negative control does not match candidate ($field)" }
    }
    true
}

def capture-frames [capture: record] {
    # Hash the very bytes being parsed, not merely an earlier read of the path.
    let bytes = (open --raw $capture.capture_path | into binary)
    if ($bytes | hash sha256) != $capture.capture_sha256 { fail 'capture changed before comparison' }
    frames ($bytes | decode utf-8)
}

def main [manifest_path: path] {
    let manifest_bytes = (open --raw $manifest_path | into binary)
    let manifest = ($manifest_bytes | decode utf-8 | from json)
    provenance $manifest | ignore
    let b = (capture-frames $manifest.baseline)
    let c = (capture-frames $manifest.candidate)
    let n = (capture-frames $manifest.negative)
    let comparison = (compare-frames $b $c $n)
    {schema: 1, comparator_sha256: (open --raw $SCRIPT | hash sha256), manifest_sha256: ($manifest_bytes | hash sha256), fixture_sha256: $FIXTURE_SHA256, comparison: $comparison, provenance: {baseline: $manifest.baseline, candidate: $manifest.candidate, negative: $manifest.negative}, provenance_note: 'File hashes verified; source/build/environment provenance is operator-supplied, not independently attested.'} | to json --indent 2
}

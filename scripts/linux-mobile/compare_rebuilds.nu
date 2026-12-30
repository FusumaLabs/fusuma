#!/usr/bin/env nu
# Compares two operator-supplied sets. This does not build, attest, or verify independence.
use derivative_manifest.nu [manifest validate_deb validate_payload bind_payload]

def checked [commit: string, epoch: int, inputs: record, reader: string] {
    let inventory = (manifest $commit $epoch $inputs.lock $inputs.archive $inputs.package)
    bind_payload (validate_payload (validate_deb $inventory $inputs.package) $inputs.payload) $inputs.package $inputs.payload $reader
}

# Both inputs and executables must be trusted, stable and held by the operator. Hashes
# around cmp detect accidental changes; they do not prevent swap-and-restore attacks.
export def compare [commit: string, epoch: int, first: record, second: record, reader: string] {
    if (which cmp | is-empty) { error make {msg: 'cmp is required for byte comparison'} }
    let a = (checked $commit $epoch $first $reader)
    let b = (checked $commit $epoch $second $reader)
    if $a != $b { error make {msg: 'inventoried inputs, package or staged payload differ'} }
    for key in [lock archive package payload] {
        let left = ($first | get $key | path expand)
        let right = ($second | get $key | path expand)
        # Distinct spellings don't prove distinct inodes, builds or builders.
        if $left == $right { error make {msg: 'comparison requires two separately named input paths'} }
        let result = (do { ^cmp -s $left $right } | complete)
        if $result.exit_code != 0 { error make {msg: $'byte comparison failed for ($key)'} }
    }
    if (checked $commit $epoch $first $reader) != $a or (checked $commit $epoch $second $reader) != $b {
        error make {msg: 'an input changed during comparison'}
    }
    {
        schema: 'fusuma-librem5-package-comparison-v1'
        scope: 'operator-supplied-two-set-byte-comparison-not-independent-build-attestation'
        inventory: $a
        compared: ['cargo-lock' 'vendored-source-archive' 'deb-package' 'staged-payload']
        equality: 'byte-equal-at-comparison'
    }
}

def main [--commit: string, --epoch: int, --lock-a: string, --archive-a: string, --package-a: string, --payload-a: string, --lock-b: string, --archive-b: string, --package-b: string, --payload-b: string, --reader: string] {
    if ([$commit $epoch $lock_a $archive_a $package_a $payload_a $lock_b $archive_b $package_b $payload_b $reader] | any {|v| $v == null }) {
        error make {msg: 'supply commit, epoch, both input sets and reader'}
    }
    compare $commit $epoch {lock: $lock_a archive: $archive_a package: $package_a payload: $payload_a} {lock: $lock_b archive: $archive_b package: $package_b payload: $payload_b} $reader | to json --indent 2
}

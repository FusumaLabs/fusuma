#!/usr/bin/env nu
# Offline inventory only. All claims, including physical execution, require review.
use device_evidence.nu [verify]
use ../registry/receipt.nu [strict-json]

export const TARGETS = [
    {id: 'postmarketos-phosh', profile: 'linux-phosh', distribution: 'postmarketOS'}
    {id: 'pureos-librem5-phosh', profile: 'linux-phosh', distribution: 'PureOS'}
    {id: 'postmarketos-plasma', profile: 'linux-plasma', distribution: 'postmarketOS'}
    {id: 'postmarketos-sxmo', profile: 'linux-sxmo', distribution: 'postmarketOS'}
    {id: 'ubuntu-touch-lomiri', profile: 'linux-lomiri', distribution: 'Ubuntu Touch'}
]

def sha [value: any, label: string] {
    if ($value | describe) != 'string' or not ($value =~ '^[0-9a-f]{64}$') { error make {msg: $'invalid ($label) sha256'} }
}

def read-file [path: any] {
    if ($path | describe) != 'string' or ($path | path expand --no-symlink) != $path { error make {msg: 'absolute receipt path required'} }
    let item = (ls --all --directory $path | first)
    if $item.type != 'file' { error make {msg: 'receipt must be a regular file'} }
    let data = (open --raw $path | into binary)
    if ($data | bytes length) == 0 { error make {msg: 'empty receipt'} }
    $data
}

# expected must be independently supplied, not generated from the receipts.
# Files must stay stable on a trusted private filesystem throughout this check.
export def verify-matrix [expected: record, expected_commit: string, expected_lock_sha256: string] {
    if not ($expected_commit =~ '^[0-9a-f]{40}$') { error make {msg: 'expected full commit required'} }
    sha $expected_lock_sha256 'expected lockfile'
    if ($expected | get -o schema) != 1 { error make {msg: 'unknown matrix schema'} }
    let entries = ($expected | get -o targets)
    if ($entries | describe) !~ '^(list|table)' or ($entries | length) != ($TARGETS | length) { error make {msg: 'exactly five named Linux targets required'} }
    if (($entries | each {|e| $e | get -o id } | sort) != ($TARGETS | get id | sort)) { error make {msg: 'missing, duplicate or unknown target'} }
    let paths = ($entries | each {|e| $e | get -o receipt })
    if (($paths | uniq | length) != ($TARGETS | length)) { error make {msg: 'each target requires a distinct receipt path'} }
    mut snapshots = []
    for spec in $TARGETS {
        let entry = ($entries | where id == $spec.id | first)
        for field in [model architecture] {
            let value = ($entry | get -o $field)
            if ($value | describe) != 'string' or ($value | str trim | is-empty) { error make {msg: $'missing expected ($field) for ($spec.id)'} }
        }
        if $spec.id == 'pureos-librem5-phosh' and $entry.model != 'Librem 5' { error make {msg: 'PureOS target must name Librem 5'} }
        sha ($entry | get -o binary_sha256) 'expected binary'
        let data = (read-file $entry.receipt)
        verify $data $expected_commit $spec.profile | ignore
        let doc = (strict-json $data).value
        if $doc.distribution != $spec.distribution or $doc.model != $entry.model or $doc.architecture != $entry.architecture { error make {msg: $'device identity mismatch for ($spec.id)'} }
        if $doc.binary.sha256 != $entry.binary_sha256 or $doc.lockfile.sha256 != $expected_lock_sha256 { error make {msg: $'artifact identity mismatch for ($spec.id)'} }
        $snapshots = ($snapshots | append {path: $entry.receipt, data: $data})
    }
    for snapshot in $snapshots {
        if (read-file $snapshot.path) != $snapshot.data { error make {msg: 'receipt changed during verification'} }
    }
    {outcome: 'complete-self-reported-linux-matrix-unverified', commit: $expected_commit, targets: ($TARGETS | get id), limitation: 'not proof of physical execution, artifact provenance, correct pixels, accessibility, or release acceptance'}
}

export def main [expectations: path, expected_commit: string, expected_lock_sha256: string] {
    let expected = (strict-json (read-file $expectations)).value
    verify-matrix $expected $expected_commit $expected_lock_sha256 | to json
}

#!/usr/bin/env nu
# Read-only external-font identity receipt. No downloads or rendering.
use ../registry/receipt.nu [strict-json]

const PINS = [
    {role: cbdt, bytes: 9891544, blob: bdbebfd2dfd1c0218b7684c92d99b5d9ff78f96a, tables: [CBDT CBLC]}
    {role: colr, bytes: 3038756, blob: a88cf77a3b73f883f5c9e860ddc9de5f5de32cf0, tables: [COLR CPAL]}
    {role: sbix, bytes: 9017164, blob: 2e661a477af4dee62bbeff3ca2e785d6e2a7c2d9, tables: [sbix]}
]

def canonical-file [path: string] {
    let normalized = ($path | path expand --no-symlink)
    if $path != $normalized { error make {msg: 'path must be absolute and normalized'} }
    let parent = ($path | path dirname)
    if (try { $parent | path expand --strict } catch { '' }) != $parent { error make {msg: 'missing or symlinked parent'} }
    let info = (try { ls --all --directory $path | first } catch { error make {msg: 'missing input'} })
    if $info.type != 'file' or (try { $path | path expand --strict } catch { '' }) != $path {
        error make {msg: 'input must be a regular file without symlinks'}
    }
    $path
}

def be [bytes: binary, at: int, n: int] {
    if $at < 0 or $n <= 0 or ($at + $n) > ($bytes | bytes length) { error make {msg: 'truncated SFNT integer'} }
    $bytes | bytes at $at..<($at + $n) | into int --endian big
}

# Public only for synthetic tests. A caller-supplied spec is not a trusted pin.
export def inspect-sfnt [bytes: binary, required: list<string>, colrv1: bool] {
    let len = ($bytes | bytes length)
    if $len < 12 { error make {msg: 'truncated SFNT header'} }
    if ($bytes | bytes at 0..<4) not-in [0x[00 01 00 00] 0x[4f 54 54 4f] 0x[74 72 75 65]] { error make {msg: 'unsupported SFNT signature'} }
    let count = (be $bytes 4 2)
    if $count == 0 or (12 + $count * 16) > $len { error make {msg: 'truncated SFNT directory'} }
    mut seen = []
    mut tables = []
    for i in 0..<$count {
        let at = 12 + $i * 16
        let tag = ($bytes | bytes at $at..<($at + 4) | decode utf-8)
        if ($tag | into binary) != ($bytes | bytes at $at..<($at + 4)) or $tag in $seen { error make {msg: 'invalid or duplicate SFNT tag'} }
        $seen = ($seen | append $tag)
        let offset = (be $bytes ($at + 8) 4)
        let size = (be $bytes ($at + 12) 4)
        if $offset > $len or $size > ($len - $offset) { error make {msg: 'SFNT table exceeds file'} }
        $tables = ($tables | append {tag: $tag, offset: $offset, length: $size})
    }
    for name in $required {
        if ($tables | where tag == $name | length) != 1 { error make {msg: $'missing required table ($name)'} }
    }
    if $colrv1 {
        let colr = ($tables | where tag == COLR | first)
        if $colr.length < 2 or (be $bytes $colr.offset 2) != 1 { error make {msg: 'COLR is not version 1'} }
    }
    $tables | sort-by tag
}

def blob [bytes: binary] {
    let got = (do { $bytes | ^git hash-object --stdin } | complete)
    if $got.exit_code != 0 { error make {msg: 'git hash-object failed'} }
    let hash = ($got.stdout | str trim)
    if not ($hash =~ '^[0-9a-f]{40}$') { error make {msg: 'unexpected git hash-object output'} }
    $hash
}

# Public only for synthetic tests. The command-line path always uses PINS.
export def inspect-asset [path: string, pin: record] {
    let p = (canonical-file $path)
    let listed = (ls --all --directory $p | first | get size | into int)
    if $listed != $pin.bytes { error make {msg: $'font length mismatch: ($pin.role)'} }
    let bytes = (open --raw $p | into binary)
    if ($bytes | bytes length) != $pin.bytes or (blob $bytes) != $pin.blob { error make {msg: $'font identity mismatch: ($pin.role)'} }
    let tables = (inspect-sfnt $bytes $pin.tables ($pin.role == 'colr'))
    {role: $pin.role, path: $p, bytes: ($bytes | bytes length), git_blob: $pin.blob, sha256: ($bytes | hash sha256), tables: $tables}
}

def license [role: string, path: string] {
    let p = (canonical-file $path)
    let listed = (ls --all --directory $p | first | get size | into int)
    if $listed == 0 or $listed > 1048576 { error make {msg: 'license notice empty or unexpectedly large'} }
    let bytes = (open --raw $p | into binary)
    if ($bytes | bytes length) == 0 or ($bytes | bytes length) > 1048576 { error make {msg: 'license notice empty or unexpectedly large'} }
    {role: $role, path: $p, bytes: ($bytes | bytes length), sha256: ($bytes | hash sha256)}
}

def collect [cbdt: string, colr: string, sbix: string, ofl: string, distributor: string, artwork: string] {
    let inputs = [$cbdt $colr $sbix $ofl $distributor $artwork]
    if ($inputs | uniq | length) != 6 { error make {msg: 'six distinct input paths required'} }
    let assets = [
        (inspect-asset $cbdt $PINS.0)
        (inspect-asset $colr $PINS.1)
        (inspect-asset $sbix $PINS.2)
    ]
    let notices = [(license ofl $ofl) (license distributor $distributor) (license artwork $artwork)]
    {schema: 1, outcome: 'local-file-identity-only', assets: $assets, notices: $notices}
}

# Repeat all reads; this is change detection, not atomic attestation.
def checked [cbdt: string, colr: string, sbix: string, ofl: string, distributor: string, artwork: string] {
    let first = (collect $cbdt $colr $sbix $ofl $distributor $artwork)
    if (collect $cbdt $colr $sbix $ofl $distributor $artwork) != $first { error make {msg: 'inputs changed during inspection'} }
    $first
}

def main [] { error make {msg: 'use verify or recheck'} }

def 'main verify' [cbdt: string, colr: string, sbix: string, ofl: string, distributor: string, artwork: string] {
    checked $cbdt $colr $sbix $ofl $distributor $artwork | to json --indent 2
}

def 'main recheck' [receipt: string] {
    let path = (canonical-file $receipt)
    let old = (strict-json (open --raw $path | into binary)).value
    if ($old | columns | sort) != [assets notices outcome schema] or $old.schema != 1 or $old.outcome != 'local-file-identity-only' or ($old.assets | length) != 3 or ($old.notices | length) != 3 {
        error make {msg: 'invalid receipt envelope'}
    }
    let got = (checked $old.assets.0.path $old.assets.1.path $old.assets.2.path $old.notices.0.path $old.notices.1.path $old.notices.2.path)
    if $old != $got { error make {msg: 'receipt or staged inputs changed'} }
    $got | to json --indent 2
}

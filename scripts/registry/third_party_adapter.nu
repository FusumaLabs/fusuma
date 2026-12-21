#!/usr/bin/env nu
# Bind third-party inventory to the independently rechecked index and the exact
# approved Git object. This is read-only and does not create a registry view.
use index_identity.nu [recheck-index]
use indexed_receipt.nu [snapshot-fingerprint]
use third_party.nu [inspect-third-party]

def committed-lock [indexed: record] {
    let source = $indexed.archives.attribution.source
    let revision = $indexed.archives.attribution.input.receipt.value.source_revision
    if ($revision | describe) != 'string' or not ($revision =~ '^[0-9a-f]{40}$') { error make {msg: 'invalid approved revision'} }
    let tool = if ('/usr/bin/git' | path exists) { '/usr/bin/git' } else if ('/bin/git' | path exists) { '/bin/git' } else { error make {msg: 'trusted system git not found'} }
    let result = (with-env {} {
        let unsafe = ($env | columns | where {|name|
            let upper = ($name | str uppercase)
            ($upper | str starts-with 'GIT_') or ($upper | str starts-with 'LD_') or ($upper | str starts-with 'DYLD_')
        })
        for name in $unsafe { hide-env $name }
        with-env {GIT_NO_REPLACE_OBJECTS: '1', GIT_GRAFT_FILE: '/dev/null', GIT_CONFIG_NOSYSTEM: '1', GIT_CONFIG_GLOBAL: '/dev/null', GIT_CONFIG_SYSTEM: '/dev/null', GIT_TERMINAL_PROMPT: '0', GIT_OPTIONAL_LOCKS: '0'} {
            do { ^$tool -C $source -c core.fsmonitor=false -c core.hooksPath=/dev/null cat-file blob $'($revision):Cargo.lock' } | complete
        }
    })
    if $result.exit_code != 0 { error make {msg: 'cannot read committed Cargo.lock'} }
    let file = ($source | path join 'Cargo.lock')
    let entry = (ls --all --directory $file | first)
    let committed = ($result.stdout | into binary)
    if $entry.type != 'file' or (open --raw $file | into binary) != $committed {
        error make {msg: 'working Cargo.lock must be a regular file equal to the exact committed bytes'}
    }
    $committed
}

export def verify-third-party [indexed: record, directory: path] {
    recheck-index $indexed | ignore
    let root_entry = (ls --all --directory $directory | first)
    if $root_entry.type != 'dir' { error make {msg: 'third-party archive root must be a non-symlink directory'} }
    let root = ($directory | path expand --strict)
    let lock = (committed-lock $indexed)
    let inventory = (inspect-third-party $indexed.snapshot $lock $root)
    recheck-index $indexed | ignore
    if (committed-lock $indexed) != $lock or (inspect-third-party $indexed.snapshot $lock $root) != $inventory {
        error make {msg: 'third-party inventory or committed lock changed during verification'}
    }
    {index: $indexed, directory: $root, lock_bytes: $lock, index_sha256: (snapshot-fingerprint $indexed.snapshot), inventory: $inventory, outcome: 'inventory-only'}
}

export def recheck-third-party [verified: record] {
    let current = (verify-third-party $verified.index $verified.directory)
    if $current != $verified { error make {msg: 'third-party inventory evidence changed'} }
    $verified
}

#!/usr/bin/env nu
# Opt-in local view only. Receipts are returned after complete readback, never
# saved inside the view. Not race-proof: use a private, non-concurrently-mutated
# parent and immutable inputs. No Cargo execution or provenance is established.
use materialization_plan.nu [draft-bound-plan]
use archive_contents.nu [recheck-archive-contents]

const MAX_FILE = 128000000
const MAX_TOTAL = 512000000
const MAX_FILES = 4096

def fail [s: string] { error make {msg: $s} }

def directory-chain [parent: string] {
    let parts = ($parent | path split)
    mut current = ($parts | first)
    for component in ($parts | skip 1) {
        $current = ($current | path join $component)
        let entry = (ls -D $current | first)
        if $entry.type != 'dir' { fail $'non-directory or symlink in destination: ($current)' }
    }
}

def plain-file [path: string] {
    let entries = (ls -l -D $path)
    if ($entries | length) != 1 or $entries.0.type != 'file' { fail $'expected regular file: ($path)' }
    if $entries.0.size > ($MAX_FILE * 1b) { fail 'input too large' }
}

def checked-bytes [path: string, digest: string] {
    plain-file $path
    let bytes = (open --raw $path | into binary)
    if ($bytes | bytes length) > $MAX_FILE or ($bytes | hash sha256) != $digest { fail $'checksum or size mismatch: ($path)' }
    $bytes
}

# Enumerate hidden files too, without following a symlink. A private tree and a
# bounded depth are required; this is not an atomic filesystem snapshot.
def tree-files [dir: string, depth: int] {
    if $depth > 8 { fail 'unexpected directory depth' }
    let entries = (ls -a $dir)
    if ($entries | length) > $MAX_FILES { fail 'too many directory entries' }
    mut files = []
    for e in $entries {
        if $e.type == 'dir' {
            let children = (tree-files $e.name ($depth + 1))
            if ($children | is-empty) { fail 'unexpected empty directory' }
            $files = ($files | append $children)
        } else if $e.type == 'file' {
            $files = ($files | append $e.name)
        } else { fail 'unexpected filesystem entry' }
        if ($files | length) > $MAX_FILES { fail 'too many view files' }
    }
    $files
}

def view-receipt [content: record, ordinal: int, root: string, plan: record] {
    directory-chain $root
    mut files = []
    for f in ($plan.index | append $plan.archives) {
        let path = ($root | path join $f.destination)
        directory-chain ($path | path dirname)
        let bytes = (checked-bytes $path $f.sha256)
        $files = ($files | append {path: $f.destination, sha256: $f.sha256, bytes: ($bytes | bytes length)})
    }
    let expected = ($files | each {|f| $root | path join $f.path } | sort)
    if (tree-files $root 0 | sort) != $expected { fail 'unexpected or missing output entries' }
    # The caller checked the full bound chain before constructing the plan.
    # Repeat it after the readback rather than nesting two further full checks
    # around a pure plan projection; no success is returned between boundaries.
    recheck-archive-contents $content | ignore
    if (draft-bound-plan $content $ordinal) != $plan { fail 'bound inputs changed during materialization' }
    {outcome: 'local-view-readback-only', destination: $root, ordinal: $ordinal, original_index_sha256: $plan.original_index_sha256, files: ($files | sort-by path)}
}

# Repeat all checks against a stored receipt; this establishes consistency at
# the time of this call only, not immutable provenance or later Cargo behavior.
export def recheck-view [content: record, receipt: record] {
    let root = ($receipt | get -o destination)
    let ordinal = ($receipt | get -o ordinal)
    if ($root | describe) != 'string' or not ($root =~ '^/[A-Za-z0-9_./-]+$') or '..' in ($root | path split) or $root == '/' { fail 'invalid receipt destination' }
    if ($root | path expand --no-symlink) != $root or ($ordinal | describe) != 'int' { fail 'invalid receipt identity' }
    recheck-archive-contents $content | ignore
    let current = (view-receipt $content $ordinal $root (draft-bound-plan $content $ordinal))
    if $current != $receipt { fail 'view receipt mismatch' }
    $current
}

# Content is a live archive-content receipt, never a caller-supplied plan.
# Destination must be a new direct child of an existing symlink-free directory.
# Source parent paths can be symlinks (e.g. /tmp on macOS), but each final
# archive must be a regular file and is reread and hashed. Do not use in a
# hostile concurrently-mutated filesystem; no openat/O_NOFOLLOW guarantee.
export def materialize [content: record, ordinal: int, destination: string] {
    if not ($destination =~ '^/[A-Za-z0-9_./-]+$') or '..' in ($destination | path split) { fail 'safe absolute Unix destination without parent traversal required' }
    let root = ($destination | path expand --no-symlink)
    if $root == '/' { fail 'refusing filesystem root' }
    let parent = ($root | path dirname)
    directory-chain $parent
    if ($root | path exists -n) { fail 'destination already exists' }
    recheck-archive-contents $content | ignore
    let plan = (draft-bound-plan $content $ordinal)
    let count = (($plan.index | length) + ($plan.archives | length))
    if $count < 2 or $count > $MAX_FILES { fail 'invalid file count' }
    let total = (($plan.index | each {|f| $f.bytes | bytes length } | math sum) + ($plan.archives | each {|f| plain-file $f.source; (ls -l -D $f.source | first).size | into int } | math sum))
    if $total > $MAX_TOTAL { fail 'view exceeds size limit' }
    for f in $plan.index {
        if ($f.bytes | bytes length) > $MAX_FILE or ($f.bytes | hash sha256) != $f.sha256 { fail 'index bytes changed' }
    }
    # mkdir without -p atomically refuses a preexisting destination. Subsequent
    # operations still require exclusive ownership of the parent and new tree.
    let created = (do { ^mkdir -m 700 $root } | complete)
    if $created.exit_code != 0 { fail $'cannot create fresh destination: ($created.stderr)' }
    for f in $plan.index {
        let path = ($root | path join $f.destination)
        mkdir ($path | path dirname)
        $f.bytes | save --raw $path
    }
    for f in $plan.archives {
        let bytes = (checked-bytes $f.source $f.sha256)
        $bytes | save --raw ($root | path join $f.destination)
    }
    # Return success only after every output and all bound inputs are rechecked.
    view-receipt $content $ordinal $root $plan
}

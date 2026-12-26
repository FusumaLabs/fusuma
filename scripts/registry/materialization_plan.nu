#!/usr/bin/env nu
# A write-free local-registry view plan, not an executor or resolver.
# All source paths and snapshot bytes are caller-supplied; draft-plan alone
# cannot attest their origins or validate tar contents. No filesystem operations.
use receipt.nu [strict-json]
use index_identity.nu [index-path]
use indexed_receipt.nu [snapshot-fingerprint]
use archive_contents.nu [recheck-archive-contents]
use ../project.nu [PUBLISH]

def valid-name [x: any] { ($x | describe) == 'string' and ($x =~ '^[A-Za-z0-9_-]+$') and ($x | str length) <= 128 }
def valid-version [x: any] { ($x | describe) == 'string' and ($x =~ '^[0-9][0-9A-Za-z.+-]*$') and ($x | str length) <= 128 }

# Plans one prefix in a hypothetical empty registry root. Index contents are
# retained byte-for-byte; archives are identified by source path and digest.
# No config interpretation, feature resolution, target selection, or archive
# extraction is performed. Input source paths must be independently rechecked.
export def draft-plan [snapshot: list, candidates: list, third: list, ordinal: int] {
    if $ordinal < 1 or $ordinal > ($PUBLISH | length) { error make {msg: 'invalid prefix ordinal'} }
    let full_hash = (snapshot-fingerprint $snapshot)
    let chosen = ($PUBLISH | first $ordinal)
    let candidate_names = ($candidates | each {|p| $p.name } | sort)
    if $candidate_names != ($PUBLISH | sort) { error make {msg: 'candidate inventory differs from publish set'} }
    if ($candidates | each {|p| $p.version } | uniq | length) != 1 { error make {msg: 'candidate versions differ'} }
    let packages = ($candidates | append $third)
    mut identities = []
    mut destinations = []
    mut sources = []
    for p in $packages {
        if not (valid-name ($p | get -o name)) or not (valid-version ($p | get -o version)) or (($p | get -o checksum | describe) != 'string') or not ($p.checksum =~ '^[0-9a-f]{64}$') or (($p | get -o source | describe) != 'string') or ($p.source | is-empty) or ($p.source =~ '[\x00-\x1f\x7f]') {
            error make {msg: 'invalid package identity, checksum or source path'}
        }
        if ($p.name | str lowercase) in $PUBLISH and $p.name not-in $PUBLISH { error make {msg: 'candidate name aliases a published crate'} }
        if ($p in $third) and (($p.name | str lowercase) in $PUBLISH) { error make {msg: 'third-party candidate collision'} }
        let key = $'($p.name | str lowercase)@($p.version)'
        let dest = $'($p.name)-($p.version).crate'
        if $key in $identities or ($dest | str lowercase) in $destinations or $p.source in $sources { error make {msg: 'duplicate package, source or archive destination'} }
        $identities = ($identities | append $key)
        $destinations = ($destinations | append ($dest | str lowercase))
        $sources = ($sources | append $p.source)
    }
    let configs = ($snapshot | where path == 'config.json')
    if ($configs | length) != 1 { error make {msg: 'missing or duplicate index config'} }
    mut seen = []
    mut index = []
    for file in $snapshot {
        if $file.path == 'config.json' {
            $index = ($index | append {destination: 'index/config.json', bytes: $file.bytes, sha256: ($file.bytes | hash sha256)})
            continue
        }
        let text = ($file.bytes | decode utf-8)
        if ($text | into binary) != $file.bytes { error make {msg: 'invalid index UTF-8'} }
        mut lines = ($text | split row "\n")
        if not ($lines | is-empty) and ($lines | last) == '' { $lines = ($lines | drop) }
        if ($lines | is-empty) { error make {msg: 'empty index file'} }
        mut included_rows = []
        for line in $lines {
            if ($line | str trim | is-empty) { error make {msg: 'blank index row'} }
            let row = (strict-json ($line | into binary)).value
            let name = ($row | get -o name)
            let version = ($row | get -o vers)
            if not (valid-name $name) or not (valid-version $version) or (index-path $name) != $file.path { error make {msg: 'index identity or path mismatch'} }
            let match = ($packages | where {|p| $p.name == $name and $p.version == $version })
            if ($match | length) != 1 or ($row | get -o cksum) != $match.0.checksum { error make {msg: 'unmatched index row or checksum'} }
            let key = $'($name | str lowercase)@($version)'
            if $key in $seen { error make {msg: 'duplicate index row'} }
            $seen = ($seen | append $key)
            let included = (($name | str lowercase) not-in $PUBLISH) or ($name in $chosen)
            $included_rows = ($included_rows | append $included)
        }
        if ($included_rows | uniq | length) != 1 { error make {msg: 'cannot split mixed index file'} }
        if $included_rows.0 { $index = ($index | append {destination: $'index/($file.path)', bytes: $file.bytes, sha256: ($file.bytes | hash sha256)}) }
    }
    if ($seen | sort) != ($identities | sort) { error make {msg: 'archive without index row'} }
    let archives = ($packages | where {|p| (($p.name | str lowercase) not-in $PUBLISH) or ($p.name in $chosen) } | each {|p|
        {destination: $'($p.name)-($p.version).crate', source: $p.source, sha256: $p.checksum}
    } | sort-by destination)
    {outcome: 'unexecuted-plan-only', ordinal: $ordinal, candidates: $chosen, original_index_sha256: $full_hash, index: ($index | sort-by destination), archives: $archives}
}

# Pure projection of a live content record. Like draft-plan, this has no
# authority on its own: callers MUST independently recheck the complete content
# immediately before and after the operation in which the plan is used.
export def draft-bound-plan [content: record, ordinal: int] {
    let inventory = $content.inventory
    let archives = $inventory.index.archives
    let version = $archives.manifest.value.version
    let source = $archives.attribution.input.registry
    let candidates = ($PUBLISH | each {|name| {name: $name, version: $version, checksum: ($archives.manifest.value.packages | get $name), source: ($source | path join $'($name)-($version).crate')} })
    let third = ($inventory.inventory | each {|p| {name: $p.name, version: $p.version, checksum: $p.checksum, source: ($inventory.directory | path join $'($p.name)-($p.version).crate')} })
    draft-plan $inventory.index.snapshot $candidates $third $ordinal
}

# Bound wrapper: rechecks previously inspected archive/index/lock inputs before
# and after constructing the plan. This does not close TOCTOU, authenticate the
# supplier, validate the Cargo config, materialize files or run a consumer.
export def verified-plan [content: record, ordinal: int] {
    recheck-archive-contents $content | ignore
    let result = (draft-bound-plan $content $ordinal)
    recheck-archive-contents $content | ignore
    $result
}

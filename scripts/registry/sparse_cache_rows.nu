#!/usr/bin/env nu
# Extract lock-selected crates.io rows from the observed Cargo sparse cache v3.
# Cache contents are untrusted claims, not evidence of registry provenance.
use receipt.nu [strict-json]
use index_identity.nu [index-path]
use ../project.nu [PUBLISH]

const CRATES_IO = 'registry+https://github.com/rust-lang/crates.io-index'
const HEADER = 0x[03 02 00 00 00]

def regular [path: path, limit: filesize] {
    let entry = (ls --all --directory $path | first)
    if $entry.type != 'file' or $entry.size > $limit { error make {msg: 'bounded regular input required'} }
    open --raw $path | into binary
}

def cache-file [root: path, relative: string] {
    mut current = $root
    let parts = ($relative | split row '/')
    for component in ($parts | drop) {
        $current = ($current | path join $component)
        if (ls --all --directory $current | first).type != 'dir' { error make {msg: 'cache component is not a directory'} }
    }
    regular ($current | path join ($parts | last)) 32mb
}

# Validate the complete file, including irrelevant versions: reject duplicate
# JSON keys/versions, malformed framing, and mismatched version/name pairs.
export def sparse-rows [bytes: binary, name: string] {
    if ($bytes | length) < 8 or ($bytes | bytes at 0..<5) != $HEADER { error make {msg: 'unsupported sparse cache header'} }
    let tail = ($bytes | bytes at 5..)
    let text = ($tail | decode utf-8)
    if ($text | into binary) != $tail { error make {msg: 'cache is not UTF-8'} }
    let fields = ($text | split row (char nul))
    if ($fields | length) < 4 or ($fields | last) != '' { error make {msg: 'truncated sparse cache'} }
    let metadata = $fields.0
    if not ($metadata =~ '^(etag|last-modified): [^\r\n]+$') { error make {msg: 'unsupported cache validator'} }
    let pairs = ($fields | skip 1 | drop)
    if (($pairs | length) mod 2) != 0 { error make {msg: 'unpaired sparse cache entry'} }
    mut seen = []
    mut rows = []
    for pair in ($pairs | chunks 2) {
        let vers = $pair.0
        let line = $pair.1
        if not ($vers =~ '^[0-9][0-9A-Za-z.+-]{0,127}$') or $vers in $seen or ($line | str contains "\n") or ($line | str contains "\r") { error make {msg: 'invalid or duplicate cache version/row'} }
        let row = (strict-json ($line | into binary)).value
        if ($row | get -o name) != $name or ($row | get -o vers) != $vers { error make {msg: 'cache version or name disagrees with row'} }
        $seen = ($seen | append $vers)
        $rows = ($rows | append {vers: $vers, line: $line, row: $row})
    }
    $rows
}

# Inputs and private destination parent must remain stable during execution.
# Output failures leave a partial directory which cannot be reused.
export def extract-sparse-rows [lock: path, cache: path, destination: path] {
    let lock_bytes = (regular $lock 32mb)
    let lock_text = ($lock_bytes | decode utf-8)
    if ($lock_text | into binary) != $lock_bytes { error make {msg: 'invalid lock UTF-8'} }
    let data = ($lock_text | from toml)
    if ($data | get -o version) not-in [3 4] { error make {msg: 'unsupported lock version'} }
    let packages = ($data | get -o package)
    if not ((($packages | describe) | str starts-with 'list<') or (($packages | describe) | str starts-with 'table<')) { error make {msg: 'missing lock package list'} }
    if (ls --all --directory $cache | first).type != 'dir' { error make {msg: 'cache root must be a non-symlink directory'} }
    let source = ($cache | path expand --strict)
    let lock_path = ($lock | path expand --strict)
    let parent_path = ($destination | path dirname)
    if (ls --all --directory $parent_path | first).type != 'dir' { error make {msg: 'output parent must be an existing directory'} }
    let parent = ($parent_path | path expand --strict)
    let leaf = ($destination | path basename)
    if $leaf in ['' '.' '..'] { error make {msg: 'invalid destination'} }
    let out = ($parent | path join $leaf)
    for input in [$source $lock_path] {
        if $out == $input or ($out | str starts-with $'($input)/') or ($input | str starts-with $'($out)/') { error make {msg: 'destination overlaps input'} }
    }
    if ($out | path exists -n) { error make {msg: 'destination already exists'} }
    mut seen = []
    mut selected = []
    for p in $packages {
        let name = ($p | get -o name)
        let vers = ($p | get -o version)
        if ($name | describe) != 'string' or not ($name =~ '^[A-Za-z0-9_-]{1,128}$') or ($vers | describe) != 'string' or not ($vers =~ '^[0-9][0-9A-Za-z.+-]{0,127}$') { error make {msg: 'invalid lock identity'} }
        let key = $'($name)@($vers)'
        if $key in $seen { error make {msg: 'duplicate lock package identity'} }
        $seen = ($seen | append $key)
        let origin = ($p | get -o source)
        if $origin == null { continue }
        if $origin != $CRATES_IO or ($name | str lowercase) in $PUBLISH { error make {msg: 'unsupported source or candidate registry entry'} }
        let checksum = ($p | get -o checksum)
        if ($checksum | describe) != 'string' or not ($checksum =~ '^[0-9a-f]{64}$') { error make {msg: 'invalid lock checksum'} }
        $selected = ($selected | append {name: $name, vers: $vers, checksum: $checksum, relative: (index-path $name)})
    }
    mut files = []
    for group in ($selected | group-by relative | transpose relative items) {
        let names = ($group.items | get name | uniq)
        if ($names | length) != 1 { error make {msg: 'ambiguous index path'} }
        let bytes = (cache-file $source $group.relative)
        let rows = (sparse-rows $bytes $names.0)
        mut lines = []
        for item in ($group.items | sort-by vers) {
            let found = ($rows | where vers == $item.vers)
            if ($found | length) != 1 or ($found.0.row | get -o cksum) != $item.checksum { error make {msg: 'missing selected row or checksum mismatch'} }
            $lines = ($lines | append $found.0.line)
        }
        $files = ($files | append {relative: $group.relative, input: $bytes, output: (($lines | str join "\n") + "\n" | into binary)})
    }
    let made = (do { ^mkdir $out } | complete)
    if $made.exit_code != 0 { error make {msg: 'cannot exclusively create output'} }
    for file in $files {
        if (cache-file $source $file.relative) != $file.input { error make {msg: 'cache changed during extraction'} }
        let target = ($out | path join $file.relative)
        mkdir ($target | path dirname)
        $file.output | save --raw $target
        if (regular $target 32mb) != $file.output { error make {msg: 'output changed during extraction'} }
    }
    if (regular $lock 32mb) != $lock_bytes { error make {msg: 'lock changed during extraction'} }
    for file in $files { if (cache-file $source $file.relative) != $file.input { error make {msg: 'cache changed during extraction'} } }
    {outcome: 'local-sparse-cache-text-rows-only', packages: ($selected | length), lock_sha256: ($lock_bytes | hash sha256), destination: $out}
}

def main [--lock: path, --cache: path, --destination: path] {
    if $lock == null or $cache == null or $destination == null { error make {msg: 'required: --lock --cache <index/.cache> --destination'} }
    let result = (extract-sparse-rows $lock $cache $destination)
    print $'PASS ($result.packages) local sparse-cache rows; not provenance, publication, Cargo resolution or release qualification'
}

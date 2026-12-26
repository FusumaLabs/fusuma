#!/usr/bin/env nu
# Stage only externally supplied lock-selected crates.io rows and archive bytes.
# This is not a candidate packager, registry attestation, or release receipt.
use receipt.nu [strict-json]
use index_identity.nu [index-path]
use third_party.nu [inspect-third-party]
use ../project.nu [PUBLISH]

const CRATES_IO = 'registry+https://github.com/rust-lang/crates.io-index'

def regular [path: path] {
    let entry = (ls --all --directory $path | first)
    if $entry.type != 'file' { error make {msg: $'not a regular file: ($path)'} }
    open --raw $path | into binary
}

# Refuse symlinked components in the index tree rather than following them.
def index-file [root: path, relative: string] {
    mut current = $root
    let parts = ($relative | split row '/')
    for component in ($parts | drop) {
        $current = ($current | path join $component)
        if (ls --all --directory $current | first).type != 'dir' { error make {msg: 'index path contains a non-directory'} }
    }
    regular ($current | path join ($parts | last))
}

# Inputs must be trusted, bounded and stable, and the destination parent private.
# A partially written destination is retained on error; never retry into it.
export def stage-third-party [lock: path, index: path, archives: path, destination: path] {
    let lock_bytes = (regular $lock)
    let lock_text = ($lock_bytes | decode utf-8)
    if ($lock_text | into binary) != $lock_bytes { error make {msg: 'invalid lock UTF-8'} }
    let data = ($lock_text | from toml)
    if ($data | get -o version) not-in [3 4] { error make {msg: 'unsupported lock version'} }
    let packages = ($data | get -o package)
    if not ((($packages | describe) | str starts-with 'list<') or (($packages | describe) | str starts-with 'table<')) { error make {msg: 'missing lock package list'} }
    for dir in [$index $archives] {
        if (ls --all --directory $dir | first).type != 'dir' { error make {msg: 'input root must be a non-symlink directory'} }
    }
    let idx = ($index | path expand --strict)
    let arc = ($archives | path expand --strict)
    let parent_path = ($destination | path dirname)
    if (ls --all --directory $parent_path | first).type != 'dir' { error make {msg: 'destination parent must be an existing directory'} }
    let parent = ($parent_path | path expand --strict)
    let leaf = ($destination | path basename)
    if $leaf in ['' '.' '..'] { error make {msg: 'invalid destination'} }
    let out = ($parent | path join $leaf)
    for input in [$idx $arc] {
        if $out == $input or ($out | str starts-with $'($input)/') or ($input | str starts-with $'($out)/') { error make {msg: 'destination overlaps input'} }
    }
    if ($out | path exists -n) { error make {msg: 'destination already exists'} }
    mut seen = []
    mut selected = []
    for p in $packages {
        let name = ($p | get -o name)
        let vers = ($p | get -o version)
        if ($name | describe) != 'string' or not ($name =~ '^[A-Za-z0-9_-]{1,128}$') or ($vers | describe) != 'string' or not ($vers =~ '^[0-9][0-9A-Za-z.+-]*$') or ($vers | str length) > 128 { error make {msg: 'invalid lock identity'} }
        let key = $'($name)@($vers)'
        if $key in $seen { error make {msg: 'duplicate lock package identity'} }
        $seen = ($seen | append $key)
        let source = ($p | get -o source)
        if $source == null { continue }
        if $source != $CRATES_IO or ($name | str lowercase) in $PUBLISH { error make {msg: 'unsupported lock source or candidate registry entry'} }
        let checksum = ($p | get -o checksum)
        if ($checksum | describe) != 'string' or not ($checksum =~ '^[0-9a-f]{64}$') { error make {msg: 'invalid lock checksum'} }
        let relative = (index-path $name)
        let bytes = (index-file $idx $relative)
        let text = ($bytes | decode utf-8)
        if ($text | into binary) != $bytes { error make {msg: 'invalid index UTF-8'} }
        mut matches = []
        for line in ($text | lines) {
            if ($line | str trim | is-empty) { error make {msg: 'blank index line'} }
            let row = (strict-json ($line | into binary)).value
            if ($row | get -o name) == $name and ($row | get -o vers) == $vers { $matches = ($matches | append {line: $line, row: $row}) }
        }
        if ($matches | length) != 1 or ($matches.0.row | get -o cksum) != $checksum { error make {msg: $'index row missing, duplicate or checksum mismatch: ($key)'} }
        let filename = $'($name)-($vers).crate'
        let content = (regular ($arc | path join $filename))
        if ($content | hash sha256) != $checksum { error make {msg: $'archive checksum mismatch: ($key)'} }
        $selected = ($selected | append {name: $name, vers: $vers, relative: $relative, row: $matches.0.line, filename: $filename, checksum: $checksum})
    }
    # mkdir without -p provides exclusive creation of the output root.
    let made = (do { ^mkdir $out } | complete)
    if $made.exit_code != 0 { error make {msg: 'cannot exclusively create destination'} }
    mkdir ($out | path join index) ($out | path join third-party)
    mut snapshot = [{path: 'config.json', bytes: ('{}' | into binary)}]
    for group in ($selected | group-by relative | transpose relative items) {
        let index_file = ($out | path join index $group.relative)
        mkdir ($index_file | path dirname)
        let bytes = ((($group.items | sort-by vers | get row | str join "\n") + "\n") | into binary)
        $bytes | save --raw $index_file
        $snapshot = ($snapshot | append {path: $group.relative, bytes: $bytes})
    }
    for item in $selected {
        let content = (regular ($arc | path join $item.filename))
        if ($content | hash sha256) != $item.checksum { error make {msg: 'archive changed during staging'} }
        $content | save --raw ($out | path join third-party $item.filename)
    }
    let checked = (inspect-third-party $snapshot $lock_bytes ($out | path join third-party))
    if (regular $lock) != $lock_bytes { error make {msg: 'lock changed during staging'} }
    {outcome: 'local-third-party-inventory-only', packages: ($checked | length), lock_sha256: ($lock_bytes | hash sha256), destination: $out}
}

def main [--lock: path, --index: path, --archives: path, --destination: path] {
    if $lock == null or $index == null or $archives == null or $destination == null { error make {msg: 'required: --lock --index --archives --destination'} }
    let result = (stage-third-party $lock $index $archives $destination)
    print $'PASS local inventory only: ($result.packages) packages; not candidate provenance, Cargo resolution, publication or release qualification'
}

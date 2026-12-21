#!/usr/bin/env nu
# Read-only Cargo local-registry index identity, not dependency resolution.
use receipt.nu [strict-json]
use archive_identity.nu [verify-archives recheck-archives]
use git_attribution.nu [verify-attribution]
use ../project.nu [PUBLISH]

# Cargo index paths use ASCII lowercase names and the documented length split.
export def index-path [name: string] {
    if not ($name =~ '^[A-Za-z0-9_-]+$') { error make {msg: 'invalid index crate name'} }
    let lower = ($name | str lowercase)
    let n = ($lower | str length)
    if $n == 1 { $'1/($lower)' } else if $n == 2 { $'2/($lower)' } else if $n == 3 {
        $'3/($lower | str substring 0..<1)/($lower)'
    } else {
        $'($lower | str substring 0..<2)/($lower | str substring 2..<4)/($lower)'
    }
}

# Enumerate the local-registry index without following symlinks. Restrict path
# components to Cargo index spellings so glob-sensitive/unexpected paths fail.
def walk [dir: path, prefix: string] {
    mut files = []
    for entry in (ls --all $dir) {
        let component = ($entry.name | path basename)
        let rel = if $prefix == '' { $component } else { $'($prefix)/($component)' }
        if $rel != 'config.json' and not ($component =~ '^[a-z0-9_-]+$') {
            error make {msg: $'invalid index path: ($rel)'}
        }
        if $entry.type == 'dir' {
            if $rel == 'config.json' { error make {msg: 'index config is not a regular file'} }
            $files = ($files | append (walk $entry.name $rel))
        } else if $entry.type == 'file' {
            $files = ($files | append {path: $rel, bytes: (open --raw $entry.name | into binary)})
        } else {
            error make {msg: $'index contains symlink or nonregular entry: ($rel)'}
        }
    }
    $files
}

# Validate every line so candidate rows cannot be hidden in a different index
# file. Third-party names/versions are allowed, but must be canonical and unique.
export def inspect-index [index: path, version: string, packages: record] {
    if (($packages | columns | sort) != ($PUBLISH | sort)) { error make {msg: 'index expected set differs from approved publish set'} }
    for name in $PUBLISH {
        let digest = ($packages | get $name)
        if ($digest | describe) != 'string' or not ($digest =~ '^[0-9a-f]{64}$') { error make {msg: 'invalid expected archive checksum'} }
    }
    let root = (ls --all --directory $index | first)
    if $root.type != 'dir' { error make {msg: 'index root must be a non-symlink directory'} }
    let files = (walk $index '' | sort-by path)
    mut candidates = []
    for file in $files {
        if $file.path == 'config.json' { continue }
        let text = ($file.bytes | decode utf-8)
        if ($text | into binary) != $file.bytes { error make {msg: $'invalid UTF-8 index file: ($file.path)'} }
        mut rows = ($text | split row "\n")
        if not ($rows | is-empty) and ($rows | last) == '' { $rows = ($rows | drop) }
        if ($rows | is-empty) { error make {msg: $'empty index file: ($file.path)'} }
        mut versions = []
        for raw in $rows {
            let line = ($raw | str trim)
            if ($line | is-empty) { error make {msg: $'blank index line: ($file.path)'} }
            let row = (strict-json ($line | into binary)).value
            let name = ($row | get -o name)
            let vers = ($row | get -o vers)
            if ($name | describe) != 'string' or ($vers | describe) != 'string' or ($vers | is-empty) {
                error make {msg: $'invalid index name or version: ($file.path)'}
            }
            if (index-path $name) != $file.path { error make {msg: $'record at noncanonical index path: ($file.path)'} }
            if $vers in $versions { error make {msg: $'duplicate index version: ($file.path)'} }
            $versions = ($versions | append $vers)
            let canonical = ($name | str lowercase)
            if $canonical in $PUBLISH {
                let yanked = if 'yanked' in ($row | columns) { $row.yanked } else { false }
                if $name != $canonical or $vers != $version or ($row | get -o cksum) != ($packages | get $canonical) or $yanked != false {
                    error make {msg: $'candidate index identity mismatch: ($canonical)'}
                }
                $candidates = ($candidates | append $canonical)
            }
        }
    }
    if ($candidates | sort) != ($PUBLISH | sort) { error make {msg: 'index lacks exact candidate set'} }
    $files
}

# Both endpoints verify archives/source and exact index bytes, with no writes.
export def verify-index [archives: record] {
    recheck-archives $archives | ignore
    let index = ($archives.attribution.input.registry | path join 'index')
    let data = $archives.manifest.value
    let snapshot = (inspect-index $index $data.version $data.packages)
    recheck-archives $archives | ignore
    if (inspect-index $index $data.version $data.packages) != $snapshot { error make {msg: 'index changed during verification'} }
    {archives: $archives, snapshot: $snapshot}
}

export def recheck-index [verified: record] {
    recheck-archives $verified.archives | ignore
    let data = $verified.archives.manifest.value
    let index = ($verified.archives.attribution.input.registry | path join 'index')
    if (inspect-index $index $data.version $data.packages) != $verified.snapshot { error make {msg: 'index changed since verification'} }
    recheck-archives $verified.archives | ignore
    if (inspect-index $index $data.version $data.packages) != $verified.snapshot { error make {msg: 'index changed during verification'} }
    $verified
}

def main [--receipt: path, --registry: path, --output: path, --source: path, --revision: string, --version: string, --manifest: path] {
    if $receipt == null or $registry == null or $output == null or $source == null or $revision == null or $version == null or $manifest == null {
        error make {msg: 'required: --receipt --registry --output --source --revision --version --manifest'}
    }
    let attribution = (verify-attribution $receipt $registry $output $source $revision $version)
    let archives = (verify-archives $attribution $manifest)
    let checked = (verify-index $archives)
    recheck-index $checked | ignore
    print 'PASS staged index and archive identity only; dependency resolution, signatures and provenance are not verified'
}

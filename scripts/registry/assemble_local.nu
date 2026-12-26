#!/usr/bin/env nu
# Local, non-publication assembly. Inputs, tools and filesystem must be trusted,
# bounded and stable without concurrent writers; an error leaves an unusable
# partial destination. Approval remains a caller-supplied operator assertion.
use receipt.nu [assert-fresh-output strict-json]
use git_attribution.nu [verify-attribution recheck-attribution]
use candidate_index_rows.nu [rehearsal-row]
use candidate_inputs.nu [verify-candidate-inputs]
use ../project.nu [PUBLISH]

def regular [path: path] {
    if (ls --all --directory $path | first).type != 'file' { error make {msg: $'not a regular file: ($path)'} }
    open --raw $path | into binary
}

# Snapshot the full input tree; no symlinks, exotic entries or unexpected paths.
def snapshot [root: path, prefix: string] {
    mut files = []
    for e in (ls --all $root) {
        let component = ($e.name | path basename)
        if not ($component =~ '^[a-z0-9_-]+$') { error make {msg: 'invalid index component'} }
        let relative = if $prefix == '' { $component } else { $'($prefix)/($component)' }
        if $e.type == 'dir' { $files = ($files | append (snapshot $e.name $relative)) } else if $e.type == 'file' {
            $files = ($files | append {path: $relative, bytes: (regular $e.name)})
        } else { error make {msg: 'nonregular index entry'} }
    }
    $files | sort-by path
}

def tree [path: path] {
    if (ls --all --directory $path | first).type != 'dir' { error make {msg: 'index root must be a non-symlink directory'} }
    snapshot $path ''
}

def archives [dir: path] {
    if (ls --all --directory $dir | first).type != 'dir' { error make {msg: 'archive root must be a non-symlink directory'} }
    ls --all $dir | each {|e|
        let name = ($e.name | path basename)
        if $e.type != 'file' or not ($name =~ '^[A-Za-z0-9_.+-]+\.crate$') { error make {msg: 'archive inventory contains a nonregular or unexpected entry'} }
        {path: $name, bytes: (regular $e.name)}
    } | sort-by path
}

def save-files [files: list, dest: path] {
    for file in $files {
        let target = ($dest | path join $file.path)
        mkdir ($target | path dirname)
        $file.bytes | save --raw $target
    }
}

# Returns the LIVE content record required by rehearse; never an approval or
# publication receipt. The absent sentinel and rehearsal destination are distinct.
export def assemble [receipt: path, source: path, revision: string, version: string, manifest: path, candidate_archives: path, candidate_rows: path, third_stage: path, sentinel: path, destination: path] {
    let roots = [$source $candidate_archives $candidate_rows $third_stage]
    for root in $roots {
        if (ls --all --directory $root | first).type != 'dir' { error make {msg: 'input root must be a non-symlink directory'} }
        assert-fresh-output $destination $root | ignore
    }
    let parent = ($destination | path dirname)
    if (ls --all --directory $parent | first).type != 'dir' { error make {msg: 'destination parent must exist and be a directory'} }
    let out = (($parent | path expand --strict) | path join ($destination | path basename))
    # Resolve the existing sentinel parent just like the destination parent;
    # /tmp and /private/tmp can be aliases on macOS.
    let sent = (($sentinel | path dirname | path expand --strict) | path join ($sentinel | path basename))
    if $sent == $out or ($sent | str starts-with $'($out)/') { error make {msg: 'sentinel must remain outside the destination'} }
    let att = (verify-attribution $receipt $candidate_archives $sentinel $source $revision $version)
    let candidates = (archives $candidate_archives)
    let expected = ($PUBLISH | each {|name| $'($name)-($version).crate'} | sort)
    if ($candidates | get path | sort) != $expected { error make {msg: 'candidate archive set differs from publish set'} }
    let candidate_index = (tree $candidate_rows)
    let third_index = (tree ($third_stage | path join index))
    let third_archives = (archives ($third_stage | path join third-party))
    let derived = ($PUBLISH | each {|name| rehearsal-row ($candidate_archives | path join $'($name)-($version).crate') $name $version })
    if ($candidate_index | get path | sort) != ($derived | get path | sort) { error make {msg: 'candidate index paths differ from publish set'} }
    for item in $derived {
        let stored = ($candidate_index | where path == $item.path | first)
        if (strict-json $stored.bytes).value != $item.row { error make {msg: 'candidate row differs from archive manifest'} }
        if $item.path in ($third_index | get path) { error make {msg: 'candidate and third-party index paths conflict'} }
    }
    recheck-attribution $att | ignore
    let made = (do { ^mkdir $out } | complete)
    if $made.exit_code != 0 { error make {msg: 'cannot exclusively create destination'} }
    let registry = ($out | path join registry)
    let third = ($out | path join third-party)
    mkdir ($registry | path join index) $third
    '{"dl":"https://invalid.example"}' | save --raw ($registry | path join index config.json)
    save-files $candidates $registry
    save-files $candidate_index ($registry | path join index)
    save-files $third_index ($registry | path join index)
    save-files $third_archives $third
    if (archives $candidate_archives) != $candidates or (tree $candidate_rows) != $candidate_index or (tree ($third_stage | path join index)) != $third_index or (archives ($third_stage | path join third-party)) != $third_archives { error make {msg: 'input changed during assembly'} }
    let checked = (verify-candidate-inputs $receipt $registry $sentinel $source $revision $version $manifest $third)
    if (archives $third) != $third_archives { error make {msg: 'copied third-party archives changed'} }
    for item in ($candidate_index | append $third_index) {
        if (regular ($registry | path join index $item.path)) != $item.bytes { error make {msg: 'copied index bytes changed'} }
    }
    for item in $candidates {
        if (regular ($registry | path join $item.path)) != $item.bytes { error make {msg: 'copied candidate archive changed'} }
    }
    recheck-attribution $att | ignore
    if (archives $candidate_archives) != $candidates or (tree $candidate_rows) != $candidate_index or (tree ($third_stage | path join index)) != $third_index or (archives ($third_stage | path join third-party)) != $third_archives { error make {msg: 'input changed during verification'} }
    $checked
}

def main [--receipt: path, --source: path, --revision: string, --manifest: path, --candidate-archives: path, --candidate-rows: path, --third-stage: path, --sentinel: path, --destination: path] {
    if ([$receipt $source $revision $manifest $candidate_archives $candidate_rows $third_stage $sentinel $destination] | any {|x| $x == null }) { error make {msg: 'required: --receipt --source --revision --manifest --candidate-archives --candidate-rows --third-stage --sentinel --destination'} }
    assemble $receipt $source $revision '0.5.0' $manifest $candidate_archives $candidate_rows $third_stage $sentinel $destination | ignore
    print 'PASS local assembly and content consistency only; no Cargo resolution, provenance or publication'
}

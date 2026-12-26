#!/usr/bin/env nu
# Local offline orchestration only. A trusted stable filesystem and tools, and
# an independently supplied operator assertion, remain prerequisites.
use receipt.nu [assert-fresh-output]
use assemble_local.nu [assemble]
use offline_rehearsal.nu [rehearse]

# Validate all three paths before assembly creates anything. Resolve existing
# parents first so aliases like /tmp and /private/tmp cannot hide collisions.
export def destinations [roots: list<path>, sentinel: path, assembly: path, rehearsal: path] {
    let paths = [$sentinel $assembly $rehearsal]
    let physical = ($paths | each {|p|
        if not ($p | str starts-with '/') or '..' in ($p | path split) or '.' in ($p | path split) {
            error make {msg: 'destination paths must be absolute without traversal'}
        }
        for root in $roots { assert-fresh-output $p $root | ignore }
        let parent = ($p | path dirname)
        if (ls --all --directory $parent | first).type != 'dir' { error make {msg: 'destination parent must exist and be a directory'} }
        (($parent | path expand --strict) | path join ($p | path basename))
    })
    # Conservative also on case-sensitive filesystems: case-only collisions are
    # rejected before writing. Parents already exist and leaves do not, so one
    # fresh destination cannot be an ancestor of another.
    if ($physical | each {|p| $p | str lowercase } | uniq | length) != 3 {
        error make {msg: 'sentinel, assembly, and rehearsal must be distinct'}
    }
    let out = ($physical | get 2)
    if not ($out =~ '^/([A-Za-z0-9._-]+/)*[A-Za-z0-9._-]+$') {
        error make {msg: 'rehearsal path must be a canonical simple absolute path'}
    }
    {sentinel: $physical.0, assembly: $physical.1, rehearsal: $out}
}

# The content record stays live in the same process, including its original
# absent attribution sentinel. No synthetic receipt or approval is constructed.
export def assemble-and-rehearse [receipt: path, source: path, revision: string, manifest: path, candidate_archives: path, candidate_rows: path, third_stage: path, sentinel: path, assembly: path, rehearsal: path, cargo: path, rustc: path] {
    let paths = (destinations [$source $candidate_archives $candidate_rows $third_stage] $sentinel $assembly $rehearsal)
    let content = (assemble $receipt $source $revision '0.5.0' $manifest $candidate_archives $candidate_rows $third_stage $paths.sentinel $paths.assembly)
    rehearse $content $paths.rehearsal $cargo $rustc
}

def main [--receipt: path, --source: path, --revision: string, --manifest: path, --candidate-archives: path, --candidate-rows: path, --third-stage: path, --sentinel: path, --assembly: path, --rehearsal: path, --cargo: path, --rustc: path] {
    if ([$receipt $source $revision $manifest $candidate_archives $candidate_rows $third_stage $sentinel $assembly $rehearsal $cargo $rustc] | any {|x| $x == null }) {
        error make {msg: 'required: --receipt --source --revision --manifest --candidate-archives --candidate-rows --third-stage --sentinel --assembly --rehearsal --cargo --rustc'}
    }
    assemble-and-rehearse $receipt $source $revision $manifest $candidate_archives $candidate_rows $third_stage $sentinel $assembly $rehearsal $cargo $rustc | ignore
    print 'PASS local 21-prefix offline metadata rehearsal only; not provenance, compilation, release qualification or publication'
}

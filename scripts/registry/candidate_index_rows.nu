#!/usr/bin/env nu
# Rehearsal rows only, from Cargo-normalized archive manifests. Inputs and the
# system tar are trusted and stable; neither Git attribution nor publication is
# established. No index file or registry is modified here.
use archive_contents.nu [inspect-archive-content compare-dependencies]
use index_semantics.nu [compare-published-features]
use index_identity.nu [index-path]
use ../project.nu [PUBLISH]

def section [table: record, key: string, kind: string, target: any] {
    let deps = ($table | get -o $key)
    if $deps == null { return [] }
    if not (($deps | describe) | str starts-with 'record') { error make {msg: 'dependency table required'} }
    mut out = []
    for alias in ($deps | columns | sort) {
        let raw = ($deps | get $alias)
        let spec = if ($raw | describe) == 'string' { {version: $raw} } else { $raw }
        if not (($spec | describe) | str starts-with 'record') { error make {msg: 'invalid dependency spec'} }
        let cols = ($spec | columns)
        if ($cols | any {|k| $k not-in ['version' 'package' 'features' 'optional' 'default-features' 'default_features'] }) or ('default-features' in $cols and 'default_features' in $cols) { error make {msg: 'unsupported dependency source or fields'} }
        let package = ($spec | get -o package)
        let defaults = if 'default-features' in $cols { $spec | get 'default-features' } else if 'default_features' in $cols { $spec.default_features } else { true }
        $out = ($out | append {name: $alias, req: ($spec | get -o version), features: ($spec | get -o features | default []), optional: ($spec | get -o optional | default false), default_features: $defaults, target: $target, kind: $kind, registry: null, package: $package})
    }
    $out
}

def manifest-deps [manifest: record] {
    mut out = []
    for pair in [[dependencies normal] [dev-dependencies dev] [build-dependencies build]] { $out = ($out | append (section $manifest $pair.0 $pair.1 null)) }
    let targets = ($manifest | get -o target)
    if $targets != null {
        if not (($targets | describe) | str starts-with 'record') { error make {msg: 'invalid target table'} }
        for target in ($targets | columns | sort) {
            let table = ($targets | get $target)
            if not (($table | describe) | str starts-with 'record') { error make {msg: 'invalid target dependency table'} }
            for pair in [[dependencies normal] [dev-dependencies dev] [build-dependencies build]] { $out = ($out | append (section $table $pair.0 $pair.1 $target)) }
        }
    }
    compare-dependencies $manifest $out
    $out
}

# Feature keys containing Cargo v2 expressions must be in features2. We put
# each entire definition in one map (not split expressions for a key).
def feature-maps [manifest: record] {
    let all = ($manifest | get -o features | default {})
    if not (($all | describe) | str starts-with 'record') { error make {msg: 'invalid features table'} }
    mut primary = {}
    mut secondary = {}
    for key in ($all | columns | sort) {
        let values = ($all | get $key)
        if not (($values | describe) | str starts-with 'list<') or ($values | any {|v| ($v | describe) != 'string' }) { error make {msg: 'invalid feature definition'} }
        if ($values | any {|v| ($v | str starts-with 'dep:') or ($v =~ '^[^/]+\?/') }) {
            $secondary = ($secondary | upsert $key $values)
        } else { $primary = ($primary | upsert $key $values) }
    }
    {primary: $primary, secondary: $secondary}
}

# Read one exact member without extracting to disk. inspect-archive-content
# subsequently checks listing, member kinds, identity, dependency consistency,
# and checksum before any row is returned. Requires stable, bounded inputs.
export def rehearsal-row [archive: path, name: string, version: string] {
    if not ($name =~ '^[a-z0-9_-]+$') or not ($version =~ '^[0-9][0-9A-Za-z.+-]*$') { error make {msg: 'invalid candidate identity'} }
    let entry = (ls --all --directory $archive | first)
    if $entry.type != 'file' or $entry.size > 128mb { error make {msg: 'archive must be bounded regular file'} }
    let checksum = (open --raw $archive | hash sha256)
    let member = $'($name)-($version)/Cargo.toml'
    let tar = if ('/usr/bin/tar' | path exists) { '/usr/bin/tar' } else if ('/bin/tar' | path exists) { '/bin/tar' } else { error make {msg: 'system tar missing'} }
    let extracted = (with-env {} {
        for key in ($env | columns) {
            let upper = ($key | str uppercase)
            if ($upper | str starts-with 'LD_') or ($upper | str starts-with 'DYLD_') or $upper in ['TAR_OPTIONS' 'GZIP' 'GZIP_OPT' 'POSIXLY_CORRECT'] { hide-env $key }
        }
        do { ^$tar -xOzf $archive -- $member } | complete
    })
    if $extracted.exit_code != 0 or ($extracted.stdout | str length) > 4000000 { error make {msg: 'manifest extraction failed or too large'} }
    let manifest = ($extracted.stdout | from toml)
    let deps = (manifest-deps $manifest)
    let maps = (feature-maps $manifest)
    let links = ($manifest | get -o package.links)
    let rust_version = ($manifest | get -o package.rust-version)
    if $rust_version != null and (($rust_version | describe) != 'string' or not ($rust_version =~ '^[0-9]+\.[0-9]+(\.[0-9]+)?$')) { error make {msg: 'unsupported rust-version'} }
    mut row = {name: $name, vers: $version, deps: $deps, cksum: $checksum, features: $maps.primary, yanked: false, links: $links}
    if not ($maps.secondary | is-empty) { $row = ($row | upsert features2 $maps.secondary | upsert v 2) }
    if $rust_version != null { $row = ($row | upsert rust_version $rust_version) }
    compare-published-features $manifest $row | ignore
    let inspected = (inspect-archive-content $archive $name $version $checksum $deps)
    {outcome: 'local-rehearsal-row-only', path: (index-path $name), row: $row, manifest_sha256: $inspected.manifest_sha256}
}

# Construct candidate-only index entries in a fresh directory. Candidate files
# remain caller-owned; the caller must combine this with an independently
# verified third-party index and separately bind all inputs to the Git revision.
export def stage-rows [archives: path, destination: path, names: list<string>, version: string] {
    if ($names | is-empty) or (($names | uniq | length) != ($names | length)) { error make {msg: 'empty or duplicate candidate names'} }
    let source = ($archives | path expand --strict)
    let parent = ($destination | path dirname | path expand --strict)
    let leaf = ($destination | path basename)
    if $leaf in ['' '.' '..'] or (ls --all --directory $archives | first).type != 'dir' or (ls --all --directory ($destination | path dirname) | first).type != 'dir' { error make {msg: 'regular directories and fresh output required'} }
    let out = ($parent | path join $leaf)
    if ($out | path exists -n) or $out == $source or ($out | str starts-with $'($source)/') or ($source | str starts-with $'($out)/') { error make {msg: 'existing or overlapping output'} }
    # Preflight all rows before making any output. A failed write is left as an
    # incomplete destination and cannot be reused.
    let rows = ($names | each {|name| rehearsal-row ($source | path join $'($name)-($version).crate') $name $version })
    let made = (do { ^mkdir $out } | complete)
    if $made.exit_code != 0 { error make {msg: 'cannot exclusively create output'} }
    for result in $rows {
        let path = ($out | path join $result.path)
        mkdir ($path | path dirname)
        (($result.row | to json --raw) + (char nl)) | save --raw $path
    }
    for result in $rows {
        let name = $result.row.name
        if (rehearsal-row ($source | path join $'($name)-($version).crate') $name $version) != $result or (open --raw ($out | path join $result.path) | from json) != $result.row { error make {msg: 'input or output changed during staging'} }
    }
    {outcome: 'local-candidate-index-rows-only', directory: $out, rows: $rows}
}

def main [--archives: path, --destination: path, --version: string] {
    if $archives == null or $destination == null or $version != '0.5.0' { error make {msg: 'required: --archives --destination --version 0.5.0'} }
    let result = (stage-rows $archives $destination $PUBLISH $version)
    print $'Created ($result.rows | length) rehearsal-only candidate index rows. No publication or source provenance established.'
}
